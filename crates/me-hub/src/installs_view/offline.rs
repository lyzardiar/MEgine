use crate::{diagnostics_view::WrappedLabel, path_fmt::{clean_error_text, display_path, format_byte_size}, shell::*, state::offline::{Outcome, Phase, Status}};
use me_ui::{UiNodeId, UiStyle};
use std::path::Path;

pub(super) fn build(ui: &mut Ui<'_>, parent: UiNodeId, width: f32) {
    let offline = &ui.state.offline;
    if matches!(offline.status, Status::Idle) { return; }
    let width = (width - 16.0).max(0.0);
    let panel = ui.panel(parent, "HubOfflinePanel", UiStyle { padding: 8.0, gap: 2.0, flex_shrink: 0.0, fill_color: DETAIL,
        border_color: EDGE, border_width: 1.0, ..Default::default() });
    match &offline.status {
        Status::Idle => {}
        Status::Reading(package) => {
            ui.label(panel, "HubOfflinePhase", "Reading package preview…", TEXT, 13.0, 21.0);
            path(ui, panel, "HubOfflineFile", package, width);
        }
        Status::Review(preview) => {
            ui.label(panel, "HubOfflinePhase", "Review offline package", TEXT, 14.0, 22.0);
            ui.wrapped_label(panel, "HubOfflineIdentity", &WrappedLabel::new(&format!("MEngine {} · {} · {}-{}", preview.engine_version,
                preview.build_id, preview.host_os, preview.host_arch), width, 12.0, 4), TEXT);
            let roles = preview.roles.iter().map(|role| match role.flag() { "editor" => "Editor", "cli" => "CLI", _ => "Player" }).collect::<Vec<_>>().join(" · ");
            ui.label(panel, "HubOfflineRoles", &roles, MUTED, 11.0, 18.0);
            ui.label(panel, "HubOfflineFileLabel", "Package file", TEXT, 11.0, 17.0);
            path(ui, panel, "HubOfflineFile", &preview.package, width);
            ui.label(panel, "HubOfflineDestinationLabel", "Managed installation folder", TEXT, 11.0, 17.0);
            path(ui, panel, "HubOfflineDestination", &preview.destination, width);
            let actions = ui.row(panel, "HubOfflineActions", Some(30.0), CLEAR);
            ui.button(actions, "HubOfflineDismiss", "Cancel", (Some(65.0), 28.0), CARD, true);
            ui.button(actions, "HubOfflineInstall", "Install", (Some(74.0), 28.0), PINK, ui.state.state_error.is_none() && !offline.recovery_required);
        }
        Status::Running(job) => {
            let role_check = job.phase == Phase::Extracting && job.bytes.is_some_and(|(done, total)| total > 0 && done >= total);
            let label = if role_check { "Verifying engine roles" }
                else if job.phase == Phase::Publishing { "Publishing · finishing installation" } else { job.phase.label() };
            ui.wrapped_label(panel, "HubOfflinePhase", &WrappedLabel::new(label, width, 13.0, 3), TEXT);
            if job.phase == Phase::Extracting && !role_check && let Some((done, total)) = job.bytes {
                let text = format!("{} / {}", format_byte_size(done), format_byte_size(total));
                ui.label(panel, "HubOfflineBytes", &text, MUTED, 11.0, 18.0);
                let track = ui.panel(panel, "HubOfflineProgress", UiStyle { width: Some(width), height: Some(4.0), flex_shrink: 0.0, fill_color: EDGE, ..Default::default() });
                let fraction = if total == 0 { 0.0 } else { (done as f64 / total as f64).clamp(0.0, 1.0) as f32 };
                ui.panel(track, "HubOfflineProgressFill", UiStyle { width: Some(width * fraction), height: Some(4.0), fill_color: PINK, ..Default::default() });
            }
            let cancelling = job.cancel.load(std::sync::atomic::Ordering::Acquire) && matches!(job.phase, Phase::Extracting | Phase::Verified);
            ui.button(panel, "HubOfflineCancel", if cancelling { "Cancelling…" } else { "Cancel" }, (Some(105.0), 28.0), CARD, job.can_cancel());
        }
        Status::Recovering => { ui.label(panel, "HubOfflinePhase", "Recovering offline installations…", TEXT, 13.0, 21.0); }
        Status::Done(report) => {
            let (label, color) = match report {
                Ok(Outcome::Installed { .. }) => ("Installed", GREEN),
                Ok(Outcome::AlreadyInstalled { .. }) => ("Already installed", GREEN),
                Ok(Outcome::Recovered(_)) => ("Recovery complete", GREEN),
                Ok(Outcome::Cancelled) => ("Installation cancelled", AMBER),
                Err(_) => (if offline.recovery_required { "Recovery required" } else { "Offline installation failed" }, RED),
            };
            ui.wrapped_label(panel, "HubOfflinePhase", &WrappedLabel::new(label, width, 13.0, 3), color);
            if let Some(failure) = report.as_ref().err().or_else(|| report.as_ref().ok().and_then(Outcome::recovery)) {
                if let Some(phase) = failure.phase { ui.label(panel, "HubOfflineFailedPhase", phase.label(), MUTED, 11.0, 17.0); }
                ui.wrapped_label(panel, "HubOfflineError", &WrappedLabel::new(&clean_error_text(&failure.error.to_string()), width, 11.0, 4), RED);
                if let Some(related) = &failure.path { path(ui, panel, "HubOfflineErrorPath", related, width); }
            } else if let Ok(Outcome::Recovered(summary)) = report {
                ui.wrapped_label(panel, "HubOfflineRecovery", &WrappedLabel::new(summary, width, 11.0, 4), TEXT);
            }
            let actions = ui.row(panel, "HubOfflineActions", Some(30.0), CLEAR);
            if offline.recovery_required {
                ui.button(actions, "HubOfflineRecover", "Recover", (Some(78.0), 28.0), PINK, ui.state.state_error.is_none());
            } else if offline.last_package.is_some() && !matches!(report, Ok(Outcome::Installed { .. } | Outcome::AlreadyInstalled { .. })) {
                ui.button(actions, "HubOfflineRetry", "Retry", (Some(70.0), 28.0), PINK, ui.state.state_error.is_none());
            }
            if !offline.recovery_required { ui.button(actions, "HubOfflineDismiss", "Dismiss", (Some(70.0), 28.0), CARD, true); }
        }
    }
}

fn path(ui: &mut Ui<'_>, parent: UiNodeId, id: &str, path: &Path, width: f32) {
    ui.wrapped_label(parent, id, &WrappedLabel::new(&display_path(path), width, 11.0, 4), MUTED);
}
