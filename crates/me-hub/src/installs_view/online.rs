use crate::{diagnostics_view::WrappedLabel, path_fmt::{clean_error_text, display_path, format_byte_size}, shell::*,
    state::{offline::{Outcome, Phase}, online::{Job, RELEASE_PREFIX, RELEASES_PER_PAGE, Stage, Status}}};
use me_ui::{UiNodeId, UiStyle};
use std::sync::atomic::Ordering;

pub(super) fn build(ui: &mut Ui<'_>, parent: UiNodeId, width: f32) {
    let width = (width - 16.0).max(0.0);
    let panel = ui.panel(parent, "HubOnlinePanel", UiStyle { padding: 8.0, gap: 2.0, flex_shrink: 0.0,
        fill_color: DETAIL, border_color: EDGE, border_width: 1.0, ..Default::default() });
    let online = &ui.state.online;
    let enabled = ui.state.may_query_online();
    match &online.status {
        Status::Idle => {}
        Status::Releases => {
            ui.label(panel, "HubOnlineTitle", "Online releases", TEXT, 14.0, 24.0);
            let inline = width >= 257.0;
            let toolbar = actions(ui, panel, "HubOnlineTools", inline);
            ui.button(toolbar, "HubOnlinePrerelease", if online.show_prereleases { "Hide prereleases" } else { "Show prereleases" }, (inline.then_some(126.0), 27.0), CARD, true);
            ui.button(toolbar, "HubOnlineQuery", "Refresh", (inline.then_some(69.0), 27.0), CARD, enabled);
            ui.button(toolbar, "HubOnlineClose", "Close", (inline.then_some(49.0), 27.0), CARD, true);
            for release in online.visible() {
                let id = format!("{RELEASE_PREFIX}{}", release.tag);
                let channel = if release.prerelease { "Prerelease" } else { "Stable" };
                let node = ui.button(panel, &id, &format!("{} · {channel}", release.version), (None, 27.0), CARD, enabled);
                ui.accessible_label(node, &format!("Review MEngine {} {channel} ({})", release.version, release.tag));
            }
            let count = online.filtered().count();
            if count == 0 {
                ui.label(panel, "HubOnlineEmpty", if online.show_prereleases { "No releases found" } else { "No stable releases found" }, MUTED, 12.0, 22.0);
            } else if online.page_count() > 1 {
                let start = online.page * RELEASES_PER_PAGE;
                ui.label(panel, "HubOnlinePage", &format!("{}–{} of {count}", start + 1, (start + RELEASES_PER_PAGE).min(count)), MUTED, 11.0, 18.0);
                let paging = ui.row(panel, "HubOnlinePaging", Some(28.0), CLEAR);
                ui.button(paging, "HubOnlinePrevious", "Previous", (Some(72.0), 26.0), CARD, online.page > 0);
                ui.button(paging, "HubOnlineNext", "Next", (Some(51.0), 26.0), CARD, online.page + 1 < online.page_count());
            }
        }
        Status::Review(review) => {
            ui.label(panel, "HubOnlineTitle", "Review verified release", TEXT, 14.0, 24.0);
            wrap(ui, panel, "HubOnlineIdentity", &format!("MEngine {} · {} · {}", review.version, review.build, review.tag), width, TEXT, 2);
            ui.label(panel, "HubOnlineSize", &format!("Download size · {}", format_byte_size(review.bytes)), TEXT, 11.0, 17.0);
            ui.label(panel, "HubOnlineHashLabel", "SHA-256", TEXT, 11.0, 17.0);
            wrap(ui, panel, "HubOnlineHash", &review.sha256, width, MUTED, 4);
            ui.label(panel, "HubOnlineDestinationLabel", "Managed installation folder", TEXT, 11.0, 17.0);
            wrap(ui, panel, "HubOnlineDestination", &display_path(&review.destination), width, MUTED, 4);
            wrap(ui, panel, "HubOnlineSideBySide", "Adds a separate engine installation.", width, TEXT, 2);
            let inline = width >= 226.0;
            let row = actions(ui, panel, "HubOnlineConfirmActions", inline);
            ui.button(row, "HubOnlineBack", "Back", (inline.then_some(56.0), 28.0), CARD, true);
            ui.button(row, "HubOnlineConfirm", "Download and Install", (inline.then_some(159.0), 28.0), PINK, enabled);
        }
        Status::Working(job) => working(ui, panel, width, job),
        Status::Failed(_, stage, failure) => {
            let title = match stage {
                Stage::Query => "Release lookup failed",
                Stage::Verify => "Release verification failed",
                Stage::Download => "Download failed",
                Stage::Install(_) => "Installation failed",
            };
            wrap(ui, panel, "HubOnlineTitle", title, width, RED, 2);
            if let Some(phase) = failure.phase { ui.label(panel, "HubOnlineFailedPhase", phase.label(), MUTED, 11.0, 17.0); }
            wrap(ui, panel, "HubOnlineError", &clean_error_text(&failure.error.to_string()), width, RED, 5);
            if let Some(path) = &failure.path { wrap(ui, panel, "HubOnlineErrorPath", &display_path(path), width, MUTED, 3); }
            let row = ui.row(panel, "HubOnlineFailedActions", Some(29.0), CLEAR);
            ui.button(row, "HubOnlineBack", "Back", (Some(56.0), 27.0), CARD, true);
            ui.button(row, "HubOnlineRetry", "Retry", (Some(62.0), 27.0), PINK, enabled);
        }
        Status::Done(outcome) => {
            let (label, color) = match outcome {
                Outcome::Installed { .. } => ("Installed", GREEN),
                Outcome::AlreadyInstalled { .. } => ("Already installed", GREEN),
                Outcome::Cancelled => ("Online operation cancelled", AMBER),
                Outcome::Recovered(_) => ("Recovery complete", GREEN),
            };
            ui.label(panel, "HubOnlineTitle", label, color, 14.0, 24.0);
            let row = ui.row(panel, "HubOnlineResultActions", Some(29.0), CLEAR);
            ui.button(row, "HubOnlineBack", "Back", (Some(56.0), 27.0), CARD, true);
            ui.button(row, "HubOnlineClose", "Close", (Some(49.0), 27.0), CARD, true);
        }
    }
}

fn working(ui: &mut Ui<'_>, panel: UiNodeId, width: f32, job: &Job) {
    let phase = match job.stage {
        Stage::Query => "Checking online releases…",
        Stage::Verify => "Verifying release signature…",
        Stage::Download => "Downloading engine package…",
        Stage::Install(Phase::Publishing) => "Publishing · finishing installation",
        Stage::Install(phase) => phase.label(),
    };
    wrap(ui, panel, "HubOnlinePhase", phase, width, TEXT, 2);
    if let Some((done, total)) = job.bytes.filter(|(_, total)| *total > 0) {
        ui.label(panel, "HubOnlineBytes", &format!("{} / {}", format_byte_size(done), format_byte_size(total)), MUTED, 11.0, 18.0);
        let track = ui.panel(panel, "HubOnlineProgress", UiStyle { width: Some(width), height: Some(4.0), flex_shrink: 0.0, fill_color: EDGE, ..Default::default() });
        let fraction = (done as f64 / total as f64).clamp(0.0, 1.0) as f32;
        ui.panel(track, "HubOnlineProgressFill", UiStyle { width: Some(width * fraction), height: Some(4.0), fill_color: PINK, ..Default::default() });
    }
    let label = if job.cancel.load(Ordering::Acquire) && job.cancellable { "Cancelling…" } else { "Cancel" };
    ui.button(panel, "HubOnlineCancel", label, (Some(106.0), 28.0), CARD, job.can_cancel());
}

fn actions(ui: &mut Ui<'_>, panel: UiNodeId, id: &str, wide: bool) -> UiNodeId {
    if wide { ui.row(panel, id, Some(30.0), CLEAR) }
    else { ui.panel(panel, id, UiStyle { gap: 3.0, flex_shrink: 0.0, ..Default::default() }) }
}

fn wrap(ui: &mut Ui<'_>, panel: UiNodeId, id: &str, text: &str, width: f32, color: Color, max_lines: usize) {
    ui.wrapped_label(panel, id, &WrappedLabel::new(text, width, 11.0, max_lines), color);
}
