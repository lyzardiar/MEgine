use super::{Options, emit, error};
use crate::{catalog::Store, launch_runner::Failure, offline_install::{self, Checkpoint, Event}};
use me_project::{ProjectError, Result, atomic_ron};
use serde::Serialize;
use std::{ffi::OsString, fs, path::{Path, PathBuf}, process::{self, ExitCode}, sync::atomic::{AtomicBool, Ordering}, thread, time::Duration};

const CHECKPOINTS: [Checkpoint; 4] = [Checkpoint::Extracting, Checkpoint::Verified, Checkpoint::Renamed, Checkpoint::Registered];
static CANCEL: AtomicBool = AtomicBool::new(false);

fn checkpoint_name(checkpoint: Checkpoint) -> &'static str {
    match checkpoint {
        Checkpoint::Extracting => "Extracting",
        Checkpoint::Verified => "Verified",
        Checkpoint::Renamed => "Renamed",
        Checkpoint::Registered => "Registered",
    }
}

pub(super) fn import(store: &Store, args: &[OsString]) -> std::result::Result<ExitCode, Failure> {
    let Some((package, flags)) = args.split_first().filter(|(arg, _)| !arg.is_empty() && !arg.to_string_lossy().starts_with("--")) else {
        return Err(error("engine import requires a package path").into());
    };
    let options = Options::parse(flags, &["--phase-control", "--pause-at"], &[])?;
    let directory = options.get("--phase-control");
    let pause = options.get("--pause-at").map(|name| {
        if directory.is_none() { return Err(error("--pause-at requires --phase-control")); }
        CHECKPOINTS.into_iter().find(|&phase| name == checkpoint_name(phase)).ok_or_else(|| error("--pause-at requires Extracting, Verified, Renamed or Registered"))
    }).transpose()?;
    if directory.is_some_and(|path| path.is_empty()) { return Err(error("--phase-control requires a new directory").into()); }
    install_console_handler()?;
    let mut control = directory.map(|path| PhaseControl::new(PathBuf::from(path), pause)).transpose()?;
    let report = offline_install::import(store, Path::new(package), &CANCEL, |event| {
        if let Some(active) = &control && let Err(err) = active.observe(event, &CANCEL) {
            eprintln!("{err}");
            control = None;
        }
    });
    emit(&report);
    Ok(ExitCode::from(report.exit_code()))
}

pub(super) fn recover(store: &Store) -> ExitCode {
    match store.load_recovering().and_then(|_| offline_install::recover(store)) {
        Ok(recovery) => { emit(&recovery); ExitCode::SUCCESS }
        Err(error) => { emit(&Failure::from(error)); ExitCode::from(4) }
    }
}

pub(super) fn release(store: &Store, tag: Option<&str>, install: bool) -> std::result::Result<ExitCode, Failure> {
    use crate::online;
    install_console_handler()?;
    let Some(tag) = tag else {
        emit(&online::discover(&CANCEL)?);
        return Ok(ExitCode::SUCCESS);
    };
    if !tag.starts_with("mengine-v") { return Err(error("expected a release tag such as mengine-v2.0.0-alpha.0").into()); }
    let preview = online::preview(store, tag, &CANCEL)?;
    if !install {
        emit(&preview);
        return Ok(ExitCode::SUCCESS);
    }
    let report = online::install(store, &preview, &CANCEL, |_| {})?;
    emit(&report);
    Ok(ExitCode::from(report.exit_code()))
}

#[cfg(windows)]
fn install_console_handler() -> Result<()> {
    use windows::{core::BOOL, Win32::System::Console::{CTRL_BREAK_EVENT, CTRL_C_EVENT, GetConsoleCP, SetConsoleCtrlHandler}};

    unsafe extern "system" fn interrupt(event: u32) -> BOOL {
        let handled = matches!(event, CTRL_C_EVENT | CTRL_BREAK_EVENT);
        if handled { CANCEL.store(true, Ordering::Relaxed); }
        handled.into()
    }

    // Detached invocations can use file controls. An attached import owns the handler for its process lifetime.
    if unsafe { GetConsoleCP() } == 0 { return Ok(()); }
    unsafe { SetConsoleCtrlHandler(Some(interrupt), true) }.map_err(|err| ProjectError::new("EngineInstallControlFailed", err.to_string()))
}

#[cfg(not(windows))]
fn install_console_handler() -> Result<()> { Ok(()) }

struct PhaseControl {
    dir: PathBuf,
    pause: Option<Checkpoint>,
}

#[derive(Serialize)]
struct Marker {
    checkpoint: Checkpoint,
    pid: u32,
    bytes_read: u64,
    total_bytes: u64,
    cancellable: bool,
}

impl PhaseControl {
    fn new(dir: PathBuf, pause: Option<Checkpoint>) -> Result<Self> {
        fs::create_dir(&dir).map_err(|err| ProjectError::at("EngineInstallControlFailed", &dir, err))?;
        Ok(Self { dir, pause })
    }

    fn observe(&self, event: Event, cancel: &AtomicBool) -> Result<()> {
        let Some(checkpoint) = event.checkpoint else { return Ok(()); };
        self.mark(Marker { checkpoint, pid: process::id(), bytes_read: event.bytes_read, total_bytes: event.total_bytes, cancellable: event.cancellable }, cancel)
    }

    fn mark(&self, marker: Marker, cancel: &AtomicBool) -> Result<()> {
        let phase = checkpoint_name(marker.checkpoint);
        atomic_ron(&self.dir.join(format!("{phase}.ron")), &marker, false)?;
        if self.pause != Some(marker.checkpoint) { return Ok(()); }
        let abort = self.dir.join(format!("{phase}.cancel"));
        let resume = self.dir.join(format!("{phase}.continue"));
        let exists = |path: &Path| path.try_exists().map_err(|err| ProjectError::at("EngineInstallControlFailed", path, err));
        while !cancel.load(Ordering::Relaxed) {
            if exists(&abort)? {
                cancel.store(true, Ordering::Relaxed);
                break;
            }
            if exists(&resume)? { break; }
            thread::sleep(Duration::from_millis(20));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_phase_arguments_exit_2_without_opening_state() {
        let root = std::env::temp_dir().join(me_project::unique_id().unwrap());
        let store = Store::new(root.clone());
        for args in [
            &[][..], &[""], &["--phase-control", "control"], &["test.zip", "--pause-at", "Verified"],
            &["test.zip", "--phase-control", "control", "--pause-at", "Publishing"], &["test.zip", "--phase-control", ""],
        ] {
            let args = args.iter().copied().map(OsString::from).collect::<Vec<_>>();
            let failure = import(&store, &args).unwrap_err();
            assert_eq!(crate::cli::failure_exit(&failure), 2);
            assert!(!root.exists());
        }
    }

    #[test]
    fn phase_markers_publish_and_apply_only_the_selected_control() {
        let root = std::env::temp_dir().join(me_project::unique_id().unwrap());
        let control = PhaseControl::new(root.clone(), Some(Checkpoint::Verified)).unwrap();
        let cancel = AtomicBool::new(false);
        fs::write(root.join("Extracting.cancel"), []).unwrap();
        fs::write(root.join("Verified.cancel"), []).unwrap();
        for checkpoint in CHECKPOINTS {
            let cancellable = matches!(checkpoint, Checkpoint::Extracting | Checkpoint::Verified);
            control.mark(Marker { checkpoint, pid: process::id(), bytes_read: 1, total_bytes: 2, cancellable }, &cancel).unwrap();
            let phase = checkpoint_name(checkpoint);
            let text = fs::read_to_string(root.join(format!("{phase}.ron"))).unwrap();
            assert!(text.contains(&format!("checkpoint: {phase}")));
            assert_eq!(cancel.load(Ordering::Relaxed), checkpoint != Checkpoint::Extracting);
        }
        fs::remove_dir_all(root).unwrap();
    }
}
