mod offline;
mod online;

use crate::{diagnostics_view::WrappedLabel, install::ROLES, path_fmt::{clean_error_text, display_path, middle_elide_path}, shell::*, state::Page};
use me_ui::{UiNodeId, UiStyle};

pub fn build(ui: &mut Ui<'_>, parent: UiNodeId, width: f32) {
    let body = ui.panel(parent, "HubSettings", UiStyle { padding: 12.0, gap: 5.0, clip_children: true, flex_grow: 1.0, ..Default::default() });
    if ui.state.page == Page::Installs {
        let width = (width - 24.0).max(0.0);
        let wide = width >= 526.0;
        let toolbar = if wide { ui.row(body, "HubSettingsToolbar", Some(42.0), CLEAR) }
            else { ui.panel(body, "HubSettingsToolbar", UiStyle { gap: 4.0, flex_shrink: 0.0, ..Default::default() }) };
        let choose = ui.state.may_choose_offline();
        ui.button(toolbar, "HubImportOfflinePackage", "Import Offline Package…", (wide.then_some(184.0), 30.0), PINK, choose);
        ui.button(toolbar, "HubAddEngineBtn", if width < 194.0 { "+ Locate Engine…" } else { "+ Locate Engine Installation…" }, (wide.then_some(194.0), 30.0), CARD,
            ui.state.state_error.is_none() && !ui.state.engine_change_busy());
        ui.button(toolbar, "HubReverifyEnginesBtn", "Re-verify All", (wide.then_some(102.0), 30.0), CARD, true);
        if ui.state.online.active() { online::build(ui, body, width); }
        else {
            if ui.state.online.backend.supported() && matches!(ui.state.offline.status, crate::state::offline::Status::Idle | crate::state::offline::Status::Done(_)) {
                ui.button(body, "HubOnlineQuery", "Check Online Releases…", ((width >= 194.0).then_some(184.0), 30.0), CARD, ui.state.may_query_online());
            }
            offline::build(ui, body, width);
        }
        for (index, item) in ui.state.snapshot.installs.iter().enumerate().skip(ui.state.offset) {
            let id = format!("HubInstall_{index}");
            let card = ui.panel(body, &id, UiStyle { padding: 7.0, fill_color: CARD, ..Default::default() });
            if let Ok(install) = &item.install {
                let manifest = &install.manifest;
                let title = format!("MEngine {} · {} · {}-{}", manifest.engine_version, manifest.build_id, manifest.host_os, manifest.host_arch);
                ui.wrapped_label(card, &format!("{id}::build"), &WrappedLabel::new(&title, width - 14.0, 14.0, 4), TEXT);
                let horizontal = width >= 420.0;
                let roles = if horizontal { ui.row(card, &format!("{id}::roles"), Some(24.0), CLEAR) } else { card };
                for (role, check) in ROLES.iter().zip(&item.roles) {
                    let result = check.as_ref().map_or_else(|err| err.code.as_str(), |_| "Verified");
                    ui.label_box(roles, &format!("{id}::role_{}", role.flag()), &format!("{} · {result}", role.flag()), UiStyle {
                        width: horizontal.then_some(128.0), height: Some(22.0), text_color: if check.is_ok() { GREEN } else if result == "EngineIdentityMismatch" { RED } else { AMBER },
                        ..Default::default() }, 11.0);
                }
            } else if let Err(err) = &item.install {
                ui.label(card, &format!("{id}::error"), &clean_error_text(&err.to_string()), RED, 11.0, 23.0);
            }
            let registered = ui.state.snapshot.catalog.engines.contains(&item.root);
            ui.wrapped_label(card, &format!("{id}::path"), &WrappedLabel::new(&display_path(&item.root), width - 14.0, 11.0, 4), MUTED);
            if registered {
                ui.button(card, &format!("HubRemoveEngine_{index}"), "Remove Installation", (Some(130.0), 24.0), DETAIL, !ui.state.engine_change_busy());
            }
        }
    } else {
        let toolbar = ui.row(body, "HubSettingsToolbar", Some(42.0), CLEAR);
        ui.button(toolbar, "HubAddScanDir", "+ Add Scan Folder…", (Some(145.0), 30.0), PINK, ui.state.state_error.is_none());
        ui.button(toolbar, "HubScanRefresh", "Refresh", (Some(74.0), 30.0), CARD, true);
        for (index, path) in ui.state.snapshot.catalog.scan_dirs.iter().enumerate().skip(ui.state.offset) {
            let id = format!("HubScanRoot_{index}");
            let card = ui.row(body, &id, Some(34.0), CARD);
            let shown = middle_elide_path(path, width - 110.0, 12.0);
            ui.label_box(card, &format!("{id}::path"), &shown, UiStyle { flex_grow: 1.0, height: Some(30.0), text_color: TEXT, ..Default::default() }, 12.0);
            ui.button(card, &format!("HubRemoveScan_{index}"), "Remove", (Some(72.0), 25.0), DETAIL, true);
        }
    }
}
