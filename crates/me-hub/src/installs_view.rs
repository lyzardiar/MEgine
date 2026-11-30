use crate::{install::ROLES, shell::*, state::Page};
use me_ui::{UiNodeId, UiStyle};

pub fn build(ui: &mut Ui<'_>, parent: UiNodeId) {
    let body = ui.panel(parent, "HubSettings", UiStyle { padding: 12.0, gap: 5.0, clip_children: true, flex_grow: 1.0, ..Default::default() });
    let toolbar = ui.row(body, "HubSettingsToolbar", Some(42.0), CLEAR);
    if ui.state.page == Page::Installs {
        ui.button(toolbar, "HubAddEngineBtn", "+ Locate Engine Installation…", (Some(194.0), 30.0), PINK, ui.state.state_error.is_none());
        ui.button(toolbar, "HubReverifyEnginesBtn", "Re-verify All", (Some(102.0), 30.0), CARD, true);
        for (index, item) in ui.state.snapshot.installs.iter().enumerate().skip(ui.state.offset) {
            let card = ui.panel(body, &format!("HubInstall_{index}"), UiStyle { padding: 7.0, fill_color: CARD, ..Default::default() });
            if let Ok(install) = &item.install {
                let manifest = &install.manifest;
                ui.label(card, "HubInstall::build", &format!("MEngine {} · {} · {}-{}", manifest.engine_version, manifest.build_id, manifest.host_os, manifest.host_arch), TEXT, 14.0, 23.0);
                let roles = ui.row(card, "HubInstall::roles", Some(24.0), CLEAR);
                for (role, check) in ROLES.iter().zip(&item.roles) {
                    let result = check.as_ref().map_or_else(|err| err.code.as_str(), |_| "Verified");
                    ui.label_box(roles, "HubInstall::role", &format!("{} · {result}", role.flag()), UiStyle {
                        width: Some(128.0), height: Some(22.0), text_color: if check.is_ok() { GREEN } else if result == "EngineIdentityMismatch" { RED } else { AMBER },
                        ..Default::default() }, 11.0);
                }
            } else if let Err(err) = &item.install {
                ui.label(card, "HubInstall::error", &err.to_string(), RED, 11.0, 23.0);
            }
            let path = ui.row(card, "HubInstall::location", Some(26.0), CLEAR);
            ui.label_box(path, "HubInstall::path", &item.root.display().to_string(), UiStyle { flex_grow: 1.0, height: Some(26.0), text_color: MUTED, ..Default::default() }, 11.0);
            if ui.state.snapshot.catalog.engines.contains(&item.root) {
                ui.button(path, &format!("HubRemoveEngine_{index}"), "Remove Installation", (Some(130.0), 24.0), DETAIL, true);
            }
        }
    } else {
        ui.button(toolbar, "HubAddScanDir", "+ Add Scan Folder…", (Some(145.0), 30.0), PINK, ui.state.state_error.is_none());
        ui.button(toolbar, "HubScanRefresh", "Refresh", (Some(74.0), 30.0), CARD, true);
        for (index, path) in ui.state.snapshot.catalog.scan_dirs.iter().enumerate().skip(ui.state.offset) {
            let card = ui.row(body, "HubScanRoot", Some(34.0), CARD);
            ui.label_box(card, "HubScanRoot::path", &path.display().to_string(), UiStyle { flex_grow: 1.0, height: Some(30.0), text_color: TEXT, ..Default::default() }, 12.0);
            ui.button(card, &format!("HubRemoveScan_{index}"), "Remove", (Some(72.0), 25.0), DETAIL, true);
        }
    }
}
