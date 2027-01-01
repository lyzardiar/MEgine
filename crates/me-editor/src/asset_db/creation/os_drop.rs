//! Explorer sends a separate event for each path and omits the drop coordinates.
mod files;
#[cfg(test)]
mod tests;

use crate::state::{ActiveModal, AssetTypeFilter, EditorState, FocusedInput, OpenMenu};
use me_app::App;
use me_ui::UiTree;
use std::{collections::VecDeque, fs::File, path::PathBuf, thread::JoinHandle, time::{Duration, Instant}};

#[cfg(test)]
pub(crate) fn prepare_for_test(state: &EditorState, paths: Vec<PathBuf>) -> (usize, Vec<String>) {
    let batch = Batch {
        sources: paths,
        destination: state.assets_root.clone(),
        received: Instant::now(),
        selection: None,
        current_dir: state.current_dir.clone(),
        focus: state.focus_panel,
        search: String::new(),
    };
    let pins = super::pin_asset_parents(state, &batch.destination.join("incoming.asset")).unwrap();
    let prepared = files::prepare(batch, &state.project_root, pins, &Default::default()).unwrap();
    (prepared.assets.len(), prepared.errors)
}

#[derive(Default)]
pub(crate) struct Imports {
    queue: VecDeque<Batch>,
    worker: Option<JoinHandle<Result<files::Prepared, String>>>,
    cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

struct Batch {
    destination: PathBuf,
    sources: Vec<PathBuf>,
    received: Instant,
    selection: Option<PathBuf>,
    current_dir: PathBuf,
    focus: crate::state::FocusPanel,
    search: String,
}

fn editable(state: &EditorState) -> Result<(), &'static str> {
    if state.active_modal != ActiveModal::None || state.external_projects.routed() || state.open_menu != OpenMenu::None {
        return Err("Close the dialog or menu and drop files into the native Project view.");
    }
    if state.is_playing || state.is_paused || state.code.debugger.paused.is_some() {
        return Err("Stop Play mode before importing files.");
    }
    if state.assets_root != state.project_root && state.assets_root != state.project_root.join("assets") {
        return Err("This asset mount is read-only.");
    }
    Ok(())
}

fn folder(tree: &UiTree, point: [f32; 2], state: &EditorState) -> Option<PathBuf> {
    let [x, y] = point;
    if crate::controls_ctx::region_at(tree, x, y, &["ProjectBody"]).is_none() { return None; }
    let revision = crate::project_panel::project_grid_id(state);
    if !tree.iter().any(|(_, node)| node.name == revision) { return None; }
    let mut id = tree.hit_test(x, y)?;
    while let Some(node) = tree.get(id) {
        let name = node.name.as_str();
        if matches!(name, "ProjDir_Root" | "AssetFold_Root") { return Some(state.assets_root.clone()); }
        if let Some(index) = name.strip_prefix("ProjDir_").or_else(|| name.strip_prefix("AssetFold_")).and_then(|s| s.parse::<usize>().ok()) {
            let item = state.asset_index.get(index)?;
            return item.is_dir.then(|| item.path.clone());
        }
        if let Some(index) = name.strip_prefix("ProjItem_").and_then(|s| s.parse::<usize>().ok()) {
            let item = state.project_item(index)?;
            if item.is_dir { return Some(item.path); }
        }
        if name == revision {
            // A favorites collection has no physical destination.
            return state.project_favorite.is_none().then(|| state.current_dir.clone());
        }
        id = node.parent?;
    }
    None
}

#[cfg(windows)]
pub(crate) fn dropped(runner: &mut crate::NativeEditorRunner, source: PathBuf) {
    use windows_sys::Win32::{Foundation::POINT, Graphics::Gdi::ScreenToClient, UI::WindowsAndMessaging::GetCursorPos};
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let state = &mut runner.editor_state;
    if let Err(error) = editable(state) { state.log("WARN", error); return; }
    let offset = runner.docks.source.and_then(|wid| state.native_docks.region(wid)).unwrap_or_default();
    let point = runner.docks.window(runner.docks.source).or(runner.window.as_deref()).and_then(|window| {
        let RawWindowHandle::Win32(handle) = window.window_handle().ok()?.as_raw() else { return None };
        let mut p = POINT::default();
        // OLE does not deliver winit CursorMoved while Explorer owns the drag.
        let ok = unsafe { GetCursorPos(&mut p) != 0 && ScreenToClient(handle.hwnd.get() as _, &mut p) != 0 };
        let workspace = [f64::from(offset.x) + f64::from(p.x), f64::from(offset.y) + f64::from(p.y)];
        ok.then(|| crate::native_dock::logical_point(workspace, state.ui_scale_factor))
    });
    let Some(destination) = point.and_then(|p| folder(runner.last_tree.as_ref()?, p, state)) else {
        state.log("WARN", "Drop files on a Project folder or its asset grid.");
        return;
    };
    let now = Instant::now();
    if let Some(batch) = state.file_drops.queue.back_mut() && batch.destination == destination {
        batch.sources.push(source);
        batch.received = now;
    } else {
        state.file_drops.queue.push_back(Batch { destination, sources: vec![source], received: now,
            selection: state.selected_asset.clone(), current_dir: state.current_dir.clone(),
            focus: state.focus_panel, search: state.project_search.clone() });
    }
    if let Some(window) = &runner.window { window.request_redraw(); }
}

pub(crate) fn poll(state: &mut EditorState, app: &mut App) -> Option<Duration> {
    let mut published = None;
    if state.file_drops.worker.as_ref().is_some_and(|job| job.is_finished()) {
        let job = state.file_drops.worker.take().unwrap();
        match job.join() {
            Ok(Ok(prepared)) => {
                if let Err(error) = editable(state) {
                    state.log("WARN", format!("File import cancelled before publication: {error}"));
                } else {
                    let started = tracing::enabled!(target: "me_editor::slow_frame", tracing::Level::DEBUG).then(Instant::now);
                    publish(state, app, prepared);
                    published = started.map(|start| start.elapsed());
                }
            }
            Ok(Err(error)) => state.log("ERROR", format!("File import failed: {error}")),
            Err(_) => state.log("ERROR", "File import worker stopped before publication."),
        }
    }
    if state.file_drops.worker.is_some() || !state.file_drops.queue.front().is_some_and(|batch| batch.received.elapsed() >= Duration::from_millis(100)) {
        return published;
    }
    let batch = state.file_drops.queue.pop_front().unwrap();
    if batch.sources.iter().any(|source| crate::asset_db::transfer::is_package(source)) {
        match batch.sources.as_slice() {
            [path] if editable(state).is_ok() => crate::asset_db::transfer::open(state, app, false, Some(path)),
            _ => state.log("WARN", "Drop one .mepackage at a time on an editable Project panel."),
        }
        return published;
    }
    let launch = || -> Result<_, String> {
        editable(state).map_err(str::to_owned)?;
        // All files in this batch are immediate children of this same folder.
        let pins: Vec<File> = super::pin_asset_parents(state, &batch.destination.join("incoming.asset")).map_err(|e| e.to_string())?;
        let project = state.project_root.clone();
        let cancel = state.file_drops.cancel.clone();
        use crate::profiler_cpu::workers::{Job, measure};
        std::thread::Builder::new().name("project-file-import".into()).spawn(move || measure(Job::FileImport, || files::prepare(batch, &project, pins, &cancel))).map_err(|e| e.to_string())
    };
    match launch() {
        Ok(worker) => { state.file_drops.worker = Some(worker); state.log("INFO", "Importing dropped files…"); }
        Err(error) => state.log("WARN", format!("Cannot import here: {error}")),
    }
    published
}

fn publish(state: &mut EditorState, app: &mut App, mut prepared: files::Prepared) {
    let mut added = Vec::new();
    let mut errors = std::mem::take(&mut prepared.errors);
    for (staged, target) in std::mem::take(&mut prepared.assets) {
        match crate::asset_db::trash::move_pair(&staged, &target, true) {
            Ok(()) => added.push(target),
            Err(error) => {
                // A failed rollback may have left the payload at its destination.
                // Preserve the remaining staged sidecar named in the recovery error.
                if !staged.exists() && me_asset::AssetMeta::sidecar_path(&staged).exists() { prepared.retain_recovery(); }
                errors.push(format!("{}: {error}", target.display()));
            }
        }
    }
    if !added.is_empty() {
        state.refresh_assets();
        if added.iter().any(|path| crate::state::audio::is_audio(path)) { crate::state::audio::input::index_project(state, app); }
        if !crate::surface_preview::graph::active(state) && state.selected_asset == prepared.batch.selection && state.current_dir == prepared.batch.current_dir
            && state.focus_panel == prepared.batch.focus && state.project_search == prepared.batch.search
            && state.focused_input == FocusedInput::None {
            state.open_folder(prepared.batch.destination);
            state.project_search.clear();
            state.project_type_filter = AssetTypeFilter::All;
            // Route through the normal inspector draft guards and audio selection.
            let selected = &added[0];
            if let Some(index) = state.disk_entries.iter().position(|entry| &entry.path == selected) {
                crate::control_actions::route_dynamic_click(&format!("ProjItem_{index}"), false, state, app, None);
                if state.selected_asset.as_ref() == Some(selected) { state.script_ui.project_reveal.set(true); }
            }
        }
    }
    for message in &errors { state.log("WARN", format!("File import: {message}")); }
    state.log(if errors.is_empty() { "INFO" } else { "WARN" },
        format!("Imported {} file(s), skipped {}. Original files retained.{}", added.len(), errors.len(),
            if added.is_empty() { "" } else { " Use Project Trash to remove imported assets." }));
}

impl Drop for Imports {
    fn drop(&mut self) {
        // The worker only stages private files. Dropping its result removes the stage;
        // project replacement or exit must never publish it into the next session.
        self.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        if let Some(job) = self.worker.take() { let _ = job.join(); }
    }
}
