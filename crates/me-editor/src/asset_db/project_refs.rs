//! Explicit Project dependency snapshots. Only the live-scene command reads the
//! open World. This panel scans saved documents without forcing an import.
use crate::state::{ActiveModal, EditorState, FocusedInput};
use disk::{Progress, Request};
use graph::{Report, Row};
use me_app::App;
use std::{
    path::Path,
    sync::{Arc, Mutex, OnceLock, atomic::{AtomicUsize, Ordering}},
};

mod disk;
mod documents;
mod graph;
pub(crate) mod media;
mod records;
pub(crate) mod slices;
mod transfer;
mod view;
#[cfg(test)]
mod tests;

pub(crate) use view::build;
pub(crate) use transfer::transfer_paths;
#[cfg(test)]
pub(crate) fn visit_records_for_test(
    records: &[me_scene::format::EntityRecord],
    emit: &mut impl FnMut(&str, Option<me_base::AssetGuid>, &str, u32),
) {
    records::visit(records, emit);
}
const PAGE: usize = 6;
// Keep reference scans from decoding multiple saved documents simultaneously.
static DECODER: Mutex<()> = Mutex::new(());

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab { Owners, Dependencies, Issues }

#[derive(Default)]
struct Job {
    progress: Progress,
    output: OnceLock<Result<Report, String>>,
}

pub(crate) struct Session {
    serial: usize,
    job: Arc<Job>,
    target: String,
    slice: u32,
    folder: bool,
    from_trash: bool,
    revision: u64,
    project: std::path::PathBuf,
    tab: Tab,
    all: bool,
    page: usize,
}

impl Drop for Session {
    fn drop(&mut self) { self.job.progress.cancelled.store(true, Ordering::Relaxed); }
}

impl Session {
    fn reveal_id(&self, index: usize) -> String {
        format!("ProjectRefsReveal_{}_{}_{}_{}", self.serial, self.tab as u8, self.all as u8, index)
    }

    fn copy_text(&self) -> String {
        let heading = match self.tab { Tab::Owners => "Used By", Tab::Dependencies => "Dependencies", Tab::Issues => "Issues" };
        let mut value = format!("{heading} · {} · Saved fields only\n", self.target);
        for row in self.rows() {
            value.push_str(&format!("{}\t{}\t{}\n", row.depth, row.path, row.detail));
        }
        value
    }

    fn ready(&self) -> Option<&Report> { self.job.output.get()?.as_ref().ok() }

    fn rows(&self) -> &[Row] {
        let Some(report) = self.ready() else { return &[]; };
        let rows = match self.tab {
            Tab::Owners => &report.owners,
            Tab::Dependencies => &report.dependencies,
            Tab::Issues => return &report.issues,
        };
        if self.all { rows } else { &rows[..rows.partition_point(|row| row.depth == 1)] }
    }

    fn switch(&mut self, tab: Tab) { self.tab = tab; self.page = 0; }

    fn stale(&self, state: &EditorState) -> bool {
        self.project != state.project_root || self.revision != state.asset_index_revision
    }
}

fn launch(request: Request) -> Arc<Job> {
    let job = Arc::new(Job::default());
    let shared = Arc::clone(&job);
    let spawn = std::thread::Builder::new().name("project-reference-scan".into()).stack_size(16 << 20).spawn(move || {
        // Only one decoder holds a document at a time. Replacement requests own a
        // new output slot and cannot publish over one another.
        let _gate = DECODER.lock().unwrap_or_else(|err| err.into_inner());
        if shared.progress.stopped() { return; }
        use crate::profiler_cpu::workers::{Job as ProfileJob, measure};
        let result = std::panic::catch_unwind(|| measure(ProfileJob::ProjectScan, || disk::scan(&request, &shared.progress)))
            .unwrap_or_else(|_| Err("A document could not be decoded. No files were changed.".into()));
        let _ = shared.output.set(result);
    });
    if let Err(e) = spawn { let _ = job.output.set(Err(format!("Could not start scan · {e}"))); }
    job
}

fn query(state: &EditorState, path: &Path, folder: bool, from_trash: bool) -> Session {
    let target = state.rel_path(path);
    let slice = if folder || from_trash { 0 } else { state.project_sprite_slice };
    let job = launch(Request {
        project: state.project_root.clone(), assets: state.assets_root.clone(),
        target: target.clone(), slice, folder, slices: None,
    });
    static SERIAL: AtomicUsize = AtomicUsize::new(1);
    Session { serial: SERIAL.fetch_add(1, Ordering::Relaxed), job, target, slice, folder, from_trash, revision: state.asset_index_revision,
        project: state.project_root.clone(), tab: Tab::Owners, all: false, page: 0 }
}

pub(crate) fn open(state: &mut EditorState, from_trash: bool) {
    let expected = if from_trash { ActiveModal::AssetDelete } else { ActiveModal::None };
    if state.active_modal != expected { return; }
    let Some(path) = state.selected_asset.as_deref().filter(|p| p.starts_with(&state.assets_root)) else {
        state.status_message = "Select a Project asset to inspect references".into();
        return;
    };
    if !from_trash && crate::project_panel::selection::has_foreign_target(state) {
        state.status_message = "Select one asset to inspect references".into();
        return;
    }
    if !from_trash || !state.project_refs.as_ref().is_some_and(|s|
        s.from_trash && s.target == state.rel_path(path) && !s.stale(state)
    ) {
        state.project_refs = Some(query(state, path, path.is_dir(), from_trash));
    }
    state.project_split.cancel();
    state.close_menus();
    state.focused_input = FocusedInput::None;
    state.active_modal = ActiveModal::AssetReferences;
}

pub(crate) fn close(state: &mut EditorState) {
    if state.active_modal != ActiveModal::AssetReferences { return; }
    if state.project_refs.as_ref().is_some_and(|s| s.from_trash) && state.pending_asset_delete.is_some() {
        state.active_modal = ActiveModal::AssetDelete;
    } else {
        state.active_modal = ActiveModal::None;
        state.project_refs = None;
    }
}

pub(super) fn trash_summary(state: &EditorState, path: &Path) -> Option<String> {
    let s = state.project_refs.as_ref().filter(|s| s.from_trash && s.target == state.rel_path(path))?;
    if s.stale(state) { return Some("Project changed · Check saved references again".into()); }
    Some(match s.job.output.get() {
        None => "Checking saved references…".to_owned(),
        Some(Err(_)) => "Saved reference check failed · See report".to_owned(),
        Some(Ok(r)) => {
            let direct = r.owners.partition_point(|row| row.depth == 1);
            format!("Saved · {direct} direct, {} indirect, {} issues", r.owners.len() - direct, r.problem_count)
        }
    })
}

pub(crate) fn command(id: &str, state: &mut EditorState, app: &mut App) {
    if state.active_modal != ActiveModal::AssetReferences { return; }
    if matches!(id, "CloseModalBtn" | "ModalBackdrop" | "ProjectRefsClose") { close(state); return; }
    let Some(s) = state.project_refs.as_mut() else { close(state); return; };
    match id {
        "ProjectRefsUsed" => s.switch(Tab::Owners),
        "ProjectRefsUses" => s.switch(Tab::Dependencies),
        "ProjectRefsIssues" => s.switch(Tab::Issues),
        "ProjectRefsDepth" => { s.all = !s.all; s.page = 0; }
        "ProjectRefsCopy" if s.ready().is_some() => {
            state.clipboard_text = s.copy_text();
            state.status_message = if crate::inspector_panel::script_console::copy_clipboard(&state.clipboard_text) {
                "Copied saved references"
            } else { "Clipboard unavailable" }.into();
        }
        "ProjectRefsPrev" => s.page = s.page.saturating_sub(1),
        "ProjectRefsNext" if (s.page + 1) * PAGE < s.rows().len() => s.page += 1,
        "ProjectRefsRefresh" if s.job.output.get().is_some() => {
            let (tab, all, folder, trash, path) = (s.tab, s.all, s.folder, s.from_trash, s.project.join(&s.target));
            if s.project != state.project_root || state.selected_asset.as_ref() != Some(&path) { close(state); return; }
            let mut next = query(state, &path, folder, trash);
            next.tab = tab;
            next.all = all;
            state.project_refs = Some(next);
        }
        _ => {
            let Some(index) = id.rsplit_once('_').and_then(|(_, i)| i.parse::<usize>().ok()) else { return; };
            if id != s.reveal_id(index) || index / PAGE != s.page || s.tab == Tab::Issues { return; }
            let Some(row) = s.rows().get(index) else { return; };
            let path = s.project.join(&row.path);
            let Some(s) = state.project_refs.as_ref() else { return; };
            if s.stale(state) {
                state.status_message = "Project changed. Recheck references before navigating.".into();
                return;
            }
            if !path.starts_with(&state.assets_root) || !crate::project_panel::hit::can_locate_reference(state, &path) {
                state.status_message = "Asset is no longer indexed. Refresh Project and retry.".into();
                return;
            }
            close(state);
            super::trash::cancel(state);
            crate::project_panel::hit::locate_reference(state, app, path);
        }
    }
}
