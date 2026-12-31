//! Project asset exchange. Preview saved files, then recheck the same plan before publication.
mod archive;
mod input;
mod install;
mod job;
mod view;
#[cfg(test)]
mod tests;
#[cfg(all(test, windows))]
pub(crate) use tests::junction;

use crate::{menu_engine::{MenuEntry, item_ex, submenu}, project_panel::selection, state::{ActiveModal, EditorState}};
use me_app::App;
use me_ui::icons::lucide as ic;
use std::{cell::Cell, path::{Path, PathBuf}, sync::mpsc};

pub(crate) use input::{insert, key, place_cursor, preedit};
pub(crate) use job::poll;
pub(crate) use view::draw;

#[derive(Default)]
pub(crate) struct Panel {
    session: Option<Box<Session>>,
    worker: Option<mpsc::Receiver<Result<job::Plan, String>>>,
}

#[derive(Clone)]
enum Mode { Export(Vec<String>), Import }

enum Phase {
    Input,
    Queued(Option<job::Plan>),
    Working { writing: bool },
    Review(job::Plan),
    Done(job::Plan),
    Failed(String),
}

struct Session {
    project: PathBuf,
    mode: Mode,
    field: input::Field,
    phase: Phase,
    pages: Vec<usize>,
    next: Cell<Option<usize>>,
}

impl Session {
    fn set(&mut self, phase: Phase) {
        self.pages.truncate(1);
        self.next.set(None);
        self.phase = phase;
    }

    fn writing(&self) -> bool {
        matches!(self.phase, Phase::Queued(Some(_)) | Phase::Working { writing: true })
    }

    fn editing(&self) -> bool {
        matches!(self.phase, Phase::Input | Phase::Failed(_) | Phase::Review(_))
    }
}

pub(crate) fn editing(state: &EditorState) -> bool {
    state.active_modal == ActiveModal::AssetTransfer && state.asset_transfer.session.as_ref().is_some_and(|s| s.editing())
}

pub(crate) fn title(state: &EditorState) -> &'static str {
    match state.asset_transfer.session.as_ref().map(|s| &s.mode) {
        Some(Mode::Export(_)) => "Export Asset Package",
        _ => "Import Asset Package",
    }
}

fn available(state: &EditorState) -> bool {
    state.assets_root == state.project_root.join("assets") && !state.external_projects.routed()
        && !state.is_playing && !state.is_paused && state.code.debugger.paused.is_none() && !state.asset_refresh.running()
        && !crate::inspector_panel::prefab::apply::writing(state) && !crate::surface_preview::graph::active(state)
}

fn selected(state: &EditorState) -> Result<Vec<String>, &'static str> {
    let paths = if selection::is_multi(state) { selection::batch_paths(state)? } else {
        if state.project_sprite_slice != 0 || selection::has_foreign_target(state) { return Err("Select whole Project assets."); }
        vec![state.selected_asset.clone().ok_or("Select Project files or folders to export.")?]
    };
    paths.iter().map(|p| {
        let relative = p.strip_prefix(&state.assets_root).ok().and_then(Path::to_str).ok_or("Choose files in this project's assets folder.")?;
        Ok(if relative.is_empty() { "assets".into() } else { format!("assets/{}", relative.replace('\\', "/")) })
    }).collect()
}

pub(crate) fn menu(state: &EditorState) -> MenuEntry {
    let enabled = state.active_modal == ActiveModal::None && available(state);
    let export = enabled && (selection::is_multi(state) || state.selected_asset.is_some() && state.project_sprite_slice == 0 && !selection::has_foreign_target(state));
    submenu("project-transfer", Some(ic::PACKAGE), "Asset Package", vec![
        item_ex("AssetExportPackage", Some(ic::PACKAGE), "Export Selection…", "", export, false),
        item_ex("AssetImportPackage", Some(ic::IMPORT), "Import Package…", "", enabled, false),
    ])
}

pub(crate) fn is_package(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("mepackage"))
}

pub(crate) fn open(state: &mut EditorState, app: &mut App, export: bool, source: Option<&Path>) {
    if state.active_modal != ActiveModal::None || !available(state) {
        state.status_message = "Use a native assets folder in Edit mode and wait for asset refresh to finish.".into();
        return;
    }
    let (mode, path, preview) = if export {
        let paths = match selected(state) {
            Ok(paths) => paths,
            Err(reason) => { state.status_message = reason.into(); return; }
        };
        let stem = if paths.len() == 1 { Path::new(&paths[0]).file_stem().and_then(|s| s.to_str()).unwrap_or("Selection") } else { "Selection" };
        let dir = state.project_root.join("Exports");
        let file = super::creation::available(&dir, stem, "mepackage").unwrap_or_else(|_| dir.join("Selection.mepackage"));
        (Mode::Export(paths), state.rel_path(&file), true)
    } else if let Some(path) = source {
        let Some(path) = path.to_str() else { state.status_message = "Package path must be UTF-8.".into(); return; };
        (Mode::Import, path.to_owned(), true)
    } else {
        (Mode::Import, String::new(), false)
    };
    crate::scene_leave::finish_scene_text(state, app);
    crate::scene_leave::close_transient_menus(state);
    state.project_split.cancel();
    state.input_actions.suspend_capture();
    state.release_game_input();
    state.flush_game_pointer(app);
    state.ime_preedit.clear();
    state.asset_transfer.session = Some(Box::new(Session {
        project: state.project_root.clone(), mode, field: input::Field::new(path),
        phase: if preview { Phase::Queued(None) } else { Phase::Input },
        pages: vec![0], next: Cell::new(None),
    }));
    state.active_modal = ActiveModal::AssetTransfer;
}

fn close(state: &mut EditorState) {
    state.asset_transfer.session = None;
    if state.active_modal == ActiveModal::AssetTransfer {
        state.active_modal = ActiveModal::None;
        state.ime_preedit.clear();
    }
}

pub(crate) fn command(id: &str, state: &mut EditorState) {
    if state.active_modal != ActiveModal::AssetTransfer { return; }
    let Some(s) = state.asset_transfer.session.as_mut() else { close(state); return; };
    if s.writing() { return; }
    if matches!(id, "CloseModalBtn" | "ModalBackdrop" | "TransferClose") || s.project != state.project_root { close(state); return; }
    if !state.ime_preedit.is_empty() { return; }
    match id {
        "TransferPreview" if s.editing() => s.set(Phase::Queued(None)),
        "TransferConfirm" if matches!(s.phase, Phase::Review(_)) => {
            if let Phase::Review(plan) = std::mem::replace(&mut s.phase, Phase::Input) { s.set(Phase::Queued(Some(plan))); }
        }
        "TransferPrev" if s.pages.len() > 1 => { s.pages.pop(); s.next.set(None); }
        "TransferNext" => { if let Some(next) = s.next.take() { s.pages.push(next); } }
        "TransferPaste" if s.editing() => input::paste(state),
        "TransferCopy" => {
            let text = match &s.phase {
                Phase::Review(plan) | Phase::Done(plan) => job::display_path(&plan.path),
                Phase::Failed(reason) => reason.clone(),
                _ => s.field.path.clone(),
            };
            state.clipboard_text = text;
            state.status_message = if crate::inspector_panel::script_console::copy_clipboard(&state.clipboard_text) {
                "Copied to clipboard"
            } else { "System clipboard unavailable" }.into();
        }
        _ => {}
    }
}
