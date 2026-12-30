//! Read-only project asset package status and change plans.
mod view;
#[cfg(test)]
mod tests;

use crate::state::{ActiveModal, EditorState};
use me_app::App;
use me_asset::packages::{Action, PreviewAction, PreviewReport, preview};
use std::{cell::Cell, collections::BTreeMap, fmt::Write, fs, io::ErrorKind, path::{Path, PathBuf}, sync::mpsc, thread};
use winit::keyboard::KeyCode;

pub(crate) use view::draw;
pub(crate) const OPEN: &str = "AssetPackagesOpen";

const QUERIES: [(&str, &str, PreviewAction); 5] = [
    ("AssetPackagesStatus", "Status", PreviewAction::Status),
    ("AssetPackagesPlanInstall", "Install plan", PreviewAction::Plan(Action::Install { offline: false })),
    ("AssetPackagesPlanOffline", "Offline plan", PreviewAction::Plan(Action::Install { offline: true })),
    ("AssetPackagesPlanUpdate", "Update plan", PreviewAction::Plan(Action::Update)),
    ("AssetPackagesPlanRollback", "Rollback plan", PreviewAction::Plan(Action::Rollback)),
];

#[derive(Default)]
pub(crate) struct Panel {
    session: Option<Session>,
    worker: Option<mpsc::Receiver<Output>>,
}

struct Session {
    root: PathBuf,
    query: PreviewAction,
    pending: bool,
    output: Option<Output>,
    pages: Vec<usize>,
    next: Cell<Option<usize>>,
}

impl Session {
    fn request(&mut self, query: PreviewAction) {
        self.query = query;
        self.pending = true;
        self.output = None;
        self.pages.truncate(1);
        self.next.set(None);
    }
}

struct Output {
    summary: &'static str,
    text: String,
    blocked: bool,
}

impl Output {
    fn error(text: String) -> Self { Self { summary: "Check failed", text, blocked: true } }
}

pub(crate) fn open(state: &mut EditorState, app: &mut App) {
    if state.active_modal != ActiveModal::None || state.external_projects.routed() { return; }
    state.close_menus();
    state.input_actions.suspend_capture();
    state.release_game_input();
    state.flush_game_pointer(app);
    state.package_preview.session = Some(Session {
        root: state.project_root.clone(), query: PreviewAction::Status, pending: true,
        output: None, pages: vec![0], next: Cell::new(None),
    });
    state.active_modal = ActiveModal::AssetPackages;
}

fn close(state: &mut EditorState) {
    state.package_preview.session = None;
    if state.active_modal == ActiveModal::AssetPackages { state.active_modal = ActiveModal::None; }
}

pub(crate) fn command(id: &str, state: &mut EditorState) {
    if state.active_modal != ActiveModal::AssetPackages { return; }
    let Some(session) = state.package_preview.session.as_mut() else { close(state); return; };
    if session.root != state.project_root || matches!(id, "CloseModalBtn" | "ModalBackdrop") { close(state); return; }
    if let Some((_, _, query)) = QUERIES.iter().find(|(name, _, _)| *name == id) {
        if session.query != *query { session.request(*query); }
        return;
    }
    match id {
        "AssetPackagesRefresh" => session.request(session.query),
        "AssetPackagesPrev" if session.pages.len() > 1 => {
            session.pages.pop();
            session.next.set(None);
        }
        "AssetPackagesNext" => {
            if let Some(next) = session.next.take() { session.pages.push(next); }
        }
        _ => {}
    }
}

pub(crate) fn key(code: KeyCode, state: &mut EditorState) {
    let id = match code {
        KeyCode::Escape => "CloseModalBtn",
        KeyCode::ArrowLeft | KeyCode::PageUp => "AssetPackagesPrev",
        KeyCode::ArrowRight | KeyCode::PageDown => "AssetPackagesNext",
        _ => return,
    };
    command(id, state);
}

pub(crate) fn poll(state: &mut EditorState, wake: Option<impl FnOnce() + Send + 'static>) {
    if state.active_modal != ActiveModal::AssetPackages || state.package_preview.session.as_ref().is_some_and(|session| session.root != state.project_root) {
        close(state);
    }
    let panel = &mut state.package_preview;
    if let Some(worker) = &panel.worker {
        let output = match worker.try_recv() {
            Ok(output) => output,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => Output::error("Package check worker stopped. Refresh to retry.".into()),
        };
        panel.worker = None;
        // A session is pending after reopening or changing the query. Its predecessor has no result to publish.
        if let Some(session) = &mut panel.session && !session.pending { session.output = Some(output); }
    }
    let Some(session) = &mut panel.session else { return; };
    if !std::mem::take(&mut session.pending) { return; }
    let (root, query) = (session.root.clone(), session.query);
    let (send, receive) = mpsc::channel();
    match thread::Builder::new().name("asset-package-preview".into()).spawn(move || {
        let output = std::panic::catch_unwind(|| read(&root, query))
            .unwrap_or_else(|_| Output::error("Package check worker stopped. Refresh to retry.".into()));
        let _ = send.send(output);
        if let Some(wake) = wake { wake(); }
    }) {
        Ok(_) => panel.worker = Some(receive),
        Err(error) => session.output = Some(Output::error(format!("Could not start package check: {error}"))),
    }
}

fn read(root: &Path, query: PreviewAction) -> Output {
    let report = match preview(root, query) {
        Ok(report) => report,
        Err(error) => return Output::error(error),
    };
    let missing = |relative| matches!(fs::symlink_metadata(root.join(relative)), Err(error) if error.kind() == ErrorKind::NotFound);
    if query == PreviewAction::Status && report.root_requirements.is_none() && missing("Packages") && missing("assets/Packages") {
        return Output { summary: "No packages configured", text: "This project has no Packages/manifest.json.".into(), blocked: false };
    }
    render_report(report)
}

fn section(out: &mut String, title: &str, values: Option<&BTreeMap<String, String>>, empty: &str) {
    let _ = writeln!(out, "{title}");
    if let Some(values) = values.filter(|values| !values.is_empty()) {
        for (name, version) in values { let _ = writeln!(out, "  {name}  {version}"); }
    } else {
        let _ = writeln!(out, "  {empty}");
    }
    out.push('\n');
}

fn render_report(report: PreviewReport) -> Output {
    let blocked = !report.blockers.is_empty();
    let summary = match (blocked, report.changed) {
        (true, _) => "Preview blocked",
        (false, Some(true)) => "Plan ready · Changes available",
        (false, Some(false)) => "Plan ready · No installation changes",
        (false, None) => "Status ready",
    };
    let mut text = String::new();
    if blocked {
        text.push_str("Blockers\n");
        for blocker in report.blockers { let _ = writeln!(text, "  {}", blocker.message); }
        text.push('\n');
    }
    if report.action != "status" {
        section(&mut text, "Planned versions", report.planned_versions.as_ref(), if report.planned_versions.is_some() { "None" } else { "Unavailable" });
    }
    if !report.differences.is_empty() {
        text.push_str("Installed differences\n");
        for diff in report.differences {
            let installed = diff.installed.as_deref().unwrap_or("none");
            let desired = diff.desired.as_deref().unwrap_or("none");
            let note = if diff.kind == "missing_installed" { " (installed files missing)" } else { "" };
            let _ = writeln!(text, "  {}  {installed} → {desired}{note}", diff.name);
        }
        text.push('\n');
    }
    section(&mut text, "Root requirements", report.root_requirements.as_ref(), if report.root_requirements.is_some() { "None" } else { "Unavailable" });
    section(&mut text, "Locked versions", report.locked_versions.as_ref(), "None reported");
    section(&mut text, "Installed versions", report.installed_versions.as_ref(), "None reported");
    if let Some(previous) = &report.previous_versions { section(&mut text, "Previous versions", Some(previous), "None"); }
    if !report.missing_cache.is_empty() { section(&mut text, "Missing cache", Some(&report.missing_cache), ""); }
    Output { summary, text, blocked }
}
