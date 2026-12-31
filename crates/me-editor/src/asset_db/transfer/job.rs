use super::{Mode, Phase, archive, install};
use crate::{asset_db::project_refs, profiler_cpu::workers::{Job, measure}, state::{ActiveModal, EditorState}};
use std::{fmt::Write, path::{Component, Path, PathBuf}, sync::mpsc, thread};

pub(super) struct Plan {
    pub path: PathBuf,
    pub summary: String,
    pub report: String,
    fingerprint: blake3::Hash,
    additions: Vec<bool>,
}

pub(super) fn display_path(path: &Path) -> String {
    let text = path.to_string_lossy();
    #[cfg(windows)]
    if let Some(tail) = text.strip_prefix(r"\\?\") {
        return tail.strip_prefix("UNC\\").map_or_else(|| tail.to_owned(), |unc| format!(r"\\{unc}"));
    }
    text.into_owned()
}

fn resolve(project: &Path, field: &str) -> Result<PathBuf, String> {
    let field = field.trim();
    let field = field.strip_prefix('"').and_then(|s| s.strip_suffix('"')).unwrap_or(field);
    let path = Path::new(field);
    if !super::is_package(path) || field.chars().any(char::is_control) {
        return Err("Enter a .mepackage file path.".into());
    }
    if path.components().any(|c| matches!(c, Component::ParentDir)) || !path.is_absolute()
        && path.components().any(|c| matches!(c, Component::Prefix(_) | Component::RootDir))
    {
        return Err("Use a full path or a path inside this project without '..'.".into());
    }
    Ok(project.join(path))
}

fn execute(project: &Path, mode: &Mode, field: &str, expected: Option<Plan>) -> Result<Plan, String> {
    let path = resolve(project, field)?;
    let entries = match mode {
        Mode::Import => archive::read(&path)?,
        Mode::Export(roots) => {
            if path.try_exists().map_err(|error| error.to_string())? { return Err("This package already exists. Choose a new file name.".into()); }
            // A package under the source mount would be indexed as another asset on the next scan.
            let assets_root = project.join("assets").canonicalize().map_err(|error| error.to_string())?;
            for parent in path.ancestors().skip(1) {
                match parent.canonicalize() {
                    Ok(dir) if dir.starts_with(&assets_root) => return Err("Export outside the project's assets folder.".into()),
                    Ok(_) => break,
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                    Err(error) => return Err(format!("{}: {error}", parent.display())),
                }
            }
            let assets = project_refs::transfer_paths(project, roots)?;
            archive::collect(project, &assets)?
        }
    };
    if entries.is_empty() { return Err("No saved assets were found.".into()); }
    let mut hash = blake3::Hasher::new();
    let mut bytes = 0;
    for asset in &entries {
        for chunk in [asset.path.as_bytes(), &asset.meta, &asset.bytes] {
            hash.update(&(chunk.len() as u64).to_le_bytes());
            hash.update(chunk);
        }
        bytes += asset.bytes.len() + asset.meta.len();
    }
    let fingerprint = hash.finalize();
    if let Some(plan) = expected {
        if plan.path != path || plan.fingerprint != fingerprint {
            return Err("The package or its source files changed. Preview again before continuing.".into());
        }
        match mode {
            Mode::Export(_) => archive::write(&path, &entries)?,
            Mode::Import => install::apply(project, &entries, &plan.additions)?,
        }
        return Ok(plan);
    }
    let additions = match mode {
        Mode::Import => install::plan(project, &entries)?,
        Mode::Export(_) => vec![true; entries.len()],
    };
    let new = additions.iter().filter(|&&add| add).count();
    let count = entries.len();
    let mut summary = match mode {
        Mode::Import => format!("{new} new · {} identical", count - new),
        Mode::Export(roots) => format!("{} selected · {count} assets", roots.len()),
    };
    let _ = write!(summary, " · {} KiB", bytes.div_ceil(1024));
    let mut report = format!("{}\n\n", display_path(&path));
    for (asset, &add) in entries.iter().zip(&additions) {
        let label = match mode {
            Mode::Import if add => "Add",
            Mode::Import => "Keep",
            Mode::Export(roots) if roots.iter().any(|root| asset.path == *root || asset.path.strip_prefix(root).is_some_and(|s| s.starts_with('/'))) => "Selected",
            Mode::Export(_) => "Dependency",
        };
        let _ = writeln!(report, "{label}  {}", asset.path);
    }
    Ok(Plan { path, summary, report, fingerprint, additions })
}

pub(crate) fn poll(state: &mut EditorState, app: &mut me_app::App, wake: Option<impl FnOnce() + Send + 'static>) {
    let active = state.active_modal == ActiveModal::AssetTransfer
        && state.asset_transfer.session.as_ref().is_some_and(|s| s.project == state.project_root);
    if !active && !state.asset_transfer.session.as_ref().is_some_and(|s| s.writing()) { super::close(state); }
    if let Some(worker) = &state.asset_transfer.worker {
        let result = match worker.try_recv() {
            Ok(output) => output,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => Err("Asset package worker stopped. Check files before retrying.".into()),
        };
        state.asset_transfer.worker = None;
        // A closed preview can finish after another dialog has opened. Only publish to its original session.
        if let Some(s) = &mut state.asset_transfer.session && let Phase::Working { writing } = s.phase {
            let importing = matches!(s.mode, Mode::Import);
            let refresh = active && writing && importing && result.is_ok();
            match result {
                Ok(plan) if writing => {
                    state.status_message = format!("{} · {}", if importing { "Imported" } else { "Exported" }, plan.summary);
                    s.set(Phase::Done(plan));
                }
                Ok(plan) => s.set(Phase::Review(plan)),
                Err(error) => {
                    s.set(Phase::Failed(error.clone()));
                    state.log("ERROR", format!("Asset package: {error}"));
                }
            }
            if refresh { state.request_asset_refresh(app); }
            if !active { super::close(state); }
            return;
        }
    }
    let valid = active && super::available(state);
    let Some(s) = &mut state.asset_transfer.session else { return; };
    if !matches!(s.phase, Phase::Queued(_)) { return; }
    if !valid { s.set(Phase::Failed("The active project or Edit mode changed. Reopen the package.".into())); return; }
    let Phase::Queued(expected) = std::mem::replace(&mut s.phase, Phase::Input) else { unreachable!() };
    let writing = expected.is_some();
    let (project, mode, field) = (s.project.clone(), s.mode.clone(), s.field.path.clone());
    let (send, receive) = mpsc::channel();
    let worker = thread::Builder::new().name("asset-transfer".into()).stack_size(16 << 20).spawn(move || {
        let job = if writing && matches!(mode, Mode::Import) { Job::FileImport } else { Job::ProjectScan };
        let result = std::panic::catch_unwind(|| measure(job, || execute(&project, &mode, &field, expected)))
            .unwrap_or_else(|_| Err("Asset package worker stopped. Check files before retrying.".into()));
        let _ = send.send(result);
        if let Some(wake) = wake { wake(); }
    });
    match worker {
        Ok(_) => {
            state.asset_transfer.worker = Some(receive);
            s.set(Phase::Working { writing });
        }
        Err(error) => s.set(Phase::Failed(format!("Could not start asset transfer: {error}"))),
    }
}
