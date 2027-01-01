use crate::{cache_backend::{Action, ConflictReason, Health, Inspection, LockState, Phase}, diagnostics_view::WrappedLabel,
    path_fmt::{clean_error_text, display_path, format_byte_size as size, middle_elide_path, text_width}, shell::*, state::{ProjectRow, State}};
use me_ui::{Align, FlexDir, UiNodeId, UiStyle};
use std::{path::Path, sync::atomic::Ordering};

const RESCAN: &str = "HubCacheRescanBtn";
const RETRY: &str = "HubCacheRetryBtn";
const LOGS: &str = "HubCacheOpenLogBtn";

fn is_blocked(health: Health) -> bool { matches!(health, Health::ScanIoError | Health::ReparsePointBlocked) }

pub fn badge(state: &State, root: &Path, compact: bool) -> (String, Color) {
    if let Some(job) = state.cache.jobs.get(root) {
        return (match job.action { Action::Clean => "Cleaning…", Action::Rebuild => "Rebuilding…", _ => "Recovering…" }.into(), CYAN);
    }
    if let Some(failure) = state.cache.failure(root) {
        match failure.error.code.as_str() {
            "CacheInUse" | "CacheMaintenanceInProgress" => return ("Locked · In Use".into(), AMBER),
            "ReadOnlyBlocked" if !state.cache.readonly_dismissed => return ("Blocked · Check Path".into(), AMBER),
            _ => {}
        }
    }
    match state.cache.current.as_ref().filter(|(path, _)| path == root).map(|(_, result)| result) {
        Some(Ok(report)) if is_blocked(report.health) => ("Blocked · Check Path".into(), RED),
        Some(Ok(report)) if report.lock != LockState::Unlocked => ("Locked · In Use".into(), AMBER),
        Some(Ok(report)) if report.quarantine_pending => ("Recovery Needed".into(), RED),
        Some(Ok(report)) if report.reclaimable_files == 0 => ("0 B · Empty".into(), MUTED),
        Some(Ok(report)) => (format!("{} ({}{})", size(report.reclaimable_bytes), report.reclaimable_files, if compact { "" } else { " files" }), CYAN),
        Some(Err(_)) => ("Blocked · Check Path".into(), RED),
        None => ("Scanning…".into(), MUTED),
    }
}

pub fn status_hint(state: &State, row: &ProjectRow) -> String {
    let (status, _) = badge(state, &row.entry.root, false);
    format!("{} · Cache: {status} · {}", row.entry.name, display_path(&row.entry.root.join("Library/Cache")))
}

pub fn build(ui: &mut Ui<'_>, parent: UiNodeId, row: &ProjectRow, width: f32) {
    if row.project.is_err() {
        message(ui, parent, "HubCacheUnavailable", "Project Cache · Resolve project path or manifest first", MUTED, width, 2);
        return;
    }
    let root = &row.entry.root;
    ui.panel(parent, "HubCacheDivider", UiStyle { height: Some(1.0), fill_color: LINE, corner_radius: 0.0, ..Default::default() });
    let header = ui.row(parent, "HubCacheHeader", Some(24.0), CLEAR);
    let (status, tint) = badge(ui.state, root, width < 260.0);
    ui.label_box(header, "HubCacheHeader::title", "Project Cache", UiStyle { flex_grow: 1.0, height: Some(24.0), text_color: TEXT, ..Default::default() }, 13.0);
    ui.label_box(header, "HubCacheBadge", &status, UiStyle { width: Some((text_width(&status, 10.0) + 10.0).min(width - 118.0)), height: Some(20.0),
        flex_shrink: 0.0, fill_color: CARD, text_color: tint, ..Default::default() }, 10.0);
    ui.icon_button(header, RESCAN, me_ui::icons::lucide::REFRESH_CW, None, [22.0, 20.0], false);
    message(ui, parent, "HubCacheScopeHint", "Managed: Library/Cache only. Protected: assets/, *.meta, meproject.ron & EditorLayouts stay untouched.", MUTED, width, 3);
    if let Some(job) = ui.state.cache.jobs.get(root) {
        progress(ui, parent, job.action, job.phase, job.start.elapsed().as_secs(), job.cancel.load(Ordering::Acquire), width);
        return;
    }
    let report = ui.state.cache.report(root);
    if let Some(report) = report && (report.layouts_bytes > 0 || report.unmanaged_bytes > 0) {
        let protected = [("EditorLayouts", report.layouts_bytes), ("Other Library", report.unmanaged_bytes)].into_iter()
            .filter(|(_, bytes)| *bytes > 0).map(|(label, bytes)| format!("{label} {}", size(bytes))).collect::<Vec<_>>()
            .join(if width < 260.0 { "\n" } else { " · " });
        message(ui, parent, "HubCacheProtectedNote", &format!("Kept intact: {protected}"), SLATE, width, 3);
    }
    feedback(ui, parent, root, report, width);
    if let Some(report) = report { categories(ui, parent, report, width); }
    if ui.state.active.contains(root) { message(ui, parent, "HubCacheLaunchPending", "Waiting for project launch handshake…", AMBER, width, 2); }
    let buttons = ui.row(parent, "HubCacheActions", Some(25.0), CLEAR);
    button(ui, buttons, "HubCacheCleanBtn", "Clean Cache", 98.0, CARD, ui.state.cache_can(Action::Clean));
    button(ui, buttons, "HubCacheRebuildBtn", "Rebuild Cache", 108.0, CARD, ui.state.cache_can(Action::Rebuild));
    let choice = ui.state.cache_engine();
    if report.is_some_and(|r| !is_blocked(r.health) && r.lock == LockState::Unlocked && !r.quarantine_pending) && choice.chosen.is_none() {
        ui.button(parent, "HubCacheBindEngineBtn", "Bind matching CLI engine for Rebuild", (None, 24.0), CARD, true);
    }
    if let Some(action) = ui.state.cache.confirm {
        let summary = match action {
            Action::Clean => report.map(|r| format!("Clean {} ({} files) from Library/Cache, including sprite atlases? Assets, metadata & layouts stay intact.", size(r.reclaimable_bytes), r.reclaimable_files)),
            Action::Rebuild => choice.chosen.map(|(_, info)| format!("Isolate cache & rebuild with me-cli {} [{}]? The previous cache auto-restores if cook fails or is cancelled.", info.engine_version, info.build_id)),
            _ => None,
        };
        if let Some(summary) = summary {
            let id = "HubCacheConfirmRow";
            let pane = card(ui, parent, id, EDGE);
            message(ui, pane, "HubCacheConfirmRow::summary", &summary, TEXT, width - 8.0, 3);
            let row = ui.row(pane, "HubCacheConfirmRow::actions", Some(24.0), CLEAR);
            let clean = action == Action::Clean;
            button(ui, row, "HubCacheConfirmGoBtn", if clean { "Confirm Clean" } else { "Confirm Rebuild" }, if clean { 102.0 } else { 114.0 }, if clean { AMBER } else { PINK }, ui.state.cache_can(action));
            button(ui, row, "HubCacheConfirmCancelBtn", "Cancel", 64.0, DETAIL, true);
        }
    }
}

fn feedback(ui: &mut Ui<'_>, parent: UiNodeId, root: &Path, report: Option<&Inspection>, width: f32) {
    let done = ui.state.cache.results.get(root);
    let error = done.and_then(|done| done.result.as_ref().err());
    let launch = ui.state.active.contains(root);
    let lock = error.filter(|f| matches!(f.error.code.as_str(), "CacheInUse" | "CacheMaintenanceInProgress"));
    if report.is_some_and(|r| is_blocked(r.health)) || ui.state.cache.current.as_ref().is_some_and(|(r, value)| r == root && value.is_err()) {
        let path = report.and_then(|r| r.blocking_path.as_deref());
        let reason = report.and_then(|r| r.blocking_reason.as_deref()).unwrap_or("Check the path and re-scan.");
        let title = if report.is_some_and(|r| r.health == Health::ReparsePointBlocked) { "Unsafe Reparse Point Blocked" } else { "Cache Scan I/O Error" };
        let pane = card(ui, parent, "HubCacheBlockedCard", RED);
        ui.label(pane, "HubCacheBlockedCard::title", title, RED, 11.0, 18.0);
        if let Some(path) = path { ui.label(pane, "HubCacheBlockedCard::path", &middle_elide_path(path, width - 16.0, 10.0), TEXT, 10.0, 16.0); }
        message(ui, pane, "HubCacheBlockedCard::message", &clean_error_text(reason), TEXT, width - 8.0, 3);
    } else if lock.is_some() || report.is_some_and(|r| r.lock != LockState::Unlocked) {
        let conflict = lock.and_then(|f| f.lock_conflict.as_ref());
        let handle = conflict.is_some_and(|f| f.reason == ConflictReason::OsHandleSharingViolation);
        let exclusive = report.is_some_and(|r| r.lock == LockState::ActiveExclusive) || conflict.is_some_and(|c| c.active_holders.iter().any(|holder| holder.mode == me_project::active_lock::LockMode::Exclusive));
        let pane = card(ui, parent, "HubCacheLockCard", AMBER);
        let title = if handle { "File Handle Busy · 0 Files Deleted" } else if exclusive { "Cache Busy · Maintenance Running" } else { "Cache Busy · Project Is Open" };
        ui.label(pane, "HubCacheLockCard::title", title, AMBER, 11.0, 18.0);
        let holders = conflict.map(|f| &f.active_holders).or(report.map(|r| &r.holders)).into_iter().flatten()
            .map(|holder| format!("{:?} (PID {})", holder.role, holder.pid)).collect::<Vec<_>>().join(", ");
        let summary = if handle { "Close external viewers or scanners and retry. Library/Cache remains intact.".into() } else if holders.is_empty() {
            "Held by another active MEngine process. Close active sessions, then retry.".into()
        } else { format!("Held by {holders}. Close active sessions, then retry.") };
        message(ui, pane, "HubCacheLockCard::holders", &summary, TEXT, width - 8.0, 3);
        let label = done.filter(|_| lock.is_some()).map_or("Retry Check".into(), |item| format!("Retry {}", item.action.label()));
        button(ui, pane, RETRY, &label, 106.0, CARD, !launch);
    } else if let Some(failure) = error.filter(|f| f.error.code == "ReadOnlyBlocked") && !ui.state.cache.readonly_dismissed {
        let pane = card(ui, parent, "HubCacheReadOnlyCard", AMBER);
        ui.label(pane, "HubCacheReadOnlyCard::title", "Read-Only Cache Files", AMBER, 11.0, 18.0);
        ui.wrapped_label(pane, "HubCacheReadOnlyCard::message", &WrappedLabel::for_error(&failure.error, None, width - 8.0, 10.0), TEXT);
        let row = ui.row(pane, "HubCacheReadOnlyCard::actions", Some(24.0), CLEAR);
        button(ui, row, "HubCacheClearReadOnlyBtn", "Clear Read-Only & Continue", 168.0, PINK, !launch);
        button(ui, row, "HubCacheConfirmCancelBtn", "Cancel", 52.0, DETAIL, true);
    } else if let Some(report) = report.filter(|r| r.quarantine_pending || r.quarantine_bytes > 0 || r.health == Health::QuarantineResidue) {
        let pane = card(ui, parent, "HubCacheRecoveryCard", AMBER);
        let (title, message_text) = if !report.quarantine_pending { ("Orphan Residue", "Leftover folders can be purged while retaining the live cache.") }
            else if report.can_rollback { ("Cache Recovery Needed", "The previous cache was isolated. Restore it intact or purge the residue.") }
            else { ("Interrupted Purge", "Purge the partial cache residue to reset this project.") };
        ui.label(pane, "HubCacheRecoveryCard::title", &format!("{title} ({})", size(report.quarantine_bytes)), AMBER, 11.0, 18.0);
        message(ui, pane, "HubCacheRecoveryCard::message", message_text, TEXT, width - 8.0, 3);
        let row = ui.row(pane, "HubCacheRecoveryCard::actions", Some(24.0), CLEAR);
        if report.can_rollback { button(ui, row, "HubCacheRollbackBtn", "Restore Cache", 100.0, CARD, ui.state.cache_can(Action::Rollback)); }
        button(ui, row, "HubCachePurgeBtn", "Purge Residue", 108.0, if report.quarantine_pending { PINK } else { CARD }, ui.state.cache_can(Action::Purge));
    } else if let Some(done) = done.filter(|_| !ui.state.cache.readonly_dismissed) {
        let (title, color, path) = match &done.result {
            Ok(result) => (result.summary.clone(), GREEN, result.log_dir.as_ref()),
            Err(failure) => {
                let verb = if done.cancelled { "Rebuild Cancelled" } else { "Rebuild Failed" };
                let title = match failure.error.code.as_str() {
                    "RebuildFailedRestored" => format!("{verb} · Cache Restored Intact"),
                    "RebuildFailedEmpty" => format!("{verb} · Cache Remains Empty"),
                    _ => format!("{} Failed", done.action.label()),
                };
                (title, AMBER, failure.attempt_dir.as_ref())
            }
        };
        let pane = card(ui, parent, "HubCacheResultBanner", color);
        message(ui, pane, "HubCacheResultBanner::title", &title, color, width - 8.0, 3);
        if let Some(error) = error { message(ui, pane, "HubCacheResultBanner::message", &clean_error_text(&error.error.message), TEXT, width - 8.0, 3); }
        let row = ui.row(pane, "HubCacheResultBanner::actions", Some(24.0), CLEAR);
        if error.is_some() { button(ui, row, RETRY, &format!("Retry {}", done.action.label()), 102.0, PINK, !launch); }
        if path.is_some() { button(ui, row, LOGS, "Open Logs", 84.0, CARD, true); }
        if error.is_none() { button(ui, row, "HubCacheDismissResultBtn", "Dismiss", 66.0, CARD, true); }
    }
}

fn categories(ui: &mut Ui<'_>, parent: UiNodeId, report: &Inspection, width: f32) {
    let dirty: u64 = report.categories.iter().map(|category| category.dirty).sum();
    if report.health == Health::PartialOrDirty { message(ui, parent, "HubCacheDirtyHint", &format!("{dirty} incomplete or corrupt cache shard(s) · Clean or Rebuild"), AMBER, width, 2); }
    if report.reclaimable_files == 0 {
        ui.label(parent, "HubCacheNoFiles", "No derived cache files on disk", MUTED, 10.5, 18.0);
        return;
    }
    for (index, (name, category)) in ["Cooked Assets", "Sprite Atlases", "Editor Fast Cache", "Other Entries"].into_iter().zip(report.categories).enumerate() {
        let dirty = if category.dirty > 0 { format!(" · !{}", category.dirty) } else { String::new() };
        stat(ui, parent, &format!("HubCacheSub_{index}"), name, &format!("{}f · {}{dirty}", category.files, size(category.bytes)), if category.dirty > 0 { AMBER } else if category.bytes > 0 { TEXT } else { MUTED });
    }
    if report.cache_files > 0 && report.quarantine_bytes > 0 { stat(ui, parent, "HubCacheSub_quarantine", "Orphan Quarantine", &size(report.quarantine_bytes), AMBER); }
}

fn stat(ui: &mut Ui<'_>, parent: UiNodeId, id: &str, name: &str, value: &str, color: Color) {
    let row = ui.panel(parent, id, UiStyle { height: Some(18.0), direction: FlexDir::Row, justify: Some(Align::SpaceBetween), ..Default::default() });
    for (name, text) in [("name", name), ("size", value)] {
        ui.label_box(row, &format!("{id}::{name}"), text, UiStyle { width: Some(text_width(text, 10.5) + 8.0), height: Some(18.0), text_color: color, ..Default::default() }, 10.5);
    }
}

fn progress(ui: &mut Ui<'_>, parent: UiNodeId, action: Action, phase: Phase, elapsed: u64, cancelling: bool, width: f32) {
    let (title, fraction, tint) = match (action, phase, cancelling) {
        (Action::Rebuild, Phase::RollingBack, _) | (Action::Rebuild, _, true) => ("Cancelling · Restoring previous cache…", 1.0, AMBER),
        (Action::Rebuild, Phase::Cooking, _) => ("Stage 2/3 · Cooking assets & atlases…", 0.55, CYAN),
        (Action::Rebuild, Phase::Purging, _) => ("Stage 3/3 · Verifying & committing…", 0.90, CYAN),
        (Action::Rebuild, _, _) => ("Stage 1/3 · Prechecking & isolating…", 0.15, CYAN),
        (Action::Clean, Phase::Purging, _) => ("Step 2/2 · Removing isolated cache…", 0.85, CYAN),
        (Action::Clean, _, _) => ("Step 1/2 · Locking & isolating cache…", 0.35, CYAN),
        _ => ("Recovering isolated cache…", 0.55, CYAN),
    };
    let pane = card(ui, parent, "HubCacheProgressCard", EDGE);
    message(ui, pane, "HubCacheProgressCard::stage", title, tint, width - 8.0, 2);
    let bar = ui.panel(pane, "HubCacheProgressCard::bar", UiStyle { width: Some(width - 8.0), height: Some(4.0), fill_color: INPUT, corner_radius: 0.0, ..Default::default() });
    ui.panel(bar, "HubCacheProgressCard::fill", UiStyle { width: Some((width - 8.0) * fraction), height: Some(4.0), fill_color: tint, corner_radius: 0.0, ..Default::default() });
    if action == Action::Rebuild {
        ui.label(pane, "HubCacheProgressCard::elapsed", &format!("{elapsed}s / 300s"), MUTED, 10.0, 16.0);
        button(ui, pane, "HubCacheCancelBtn", if cancelling { "Cancelling & restoring…" } else { "Cancel Rebuild" }, if cancelling { 154.0 } else { 106.0 }, CARD, !cancelling && phase == Phase::Cooking);
    }
}

fn message(ui: &mut Ui<'_>, parent: UiNodeId, id: &str, text: &str, color: Color, width: f32, lines: usize) {
    ui.wrapped_label(parent, id, &WrappedLabel::new(text, width, 10.0, lines), color);
}

fn card(ui: &mut Ui<'_>, parent: UiNodeId, id: &str, tint: Color) -> UiNodeId {
    ui.panel(parent, id, UiStyle { padding: 4.0, gap: 2.0, border_width: 1.0, border_color: tint, fill_color: CARD, ..Default::default() })
}

fn button(ui: &mut Ui<'_>, parent: UiNodeId, id: &str, text: &str, width: f32, fill: Color, enabled: bool) {
    ui.button(parent, id, text, (Some(width), 24.0), fill, enabled);
}
