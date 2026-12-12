//! Build only on an explicit user command. The worker owns the CLI through exit and
//! validates the published package before the UI can report success.
mod inputs;
mod package;
#[cfg(test)]
mod tests;

use crate::state::{ActiveModal, BuildTarget, EditorState};
use me_project::{ProjectSceneEntry, cache_paths::to_display_path};
use std::{
    fs::{self, File}, io::{self, Read, Seek, SeekFrom},
    path::{Path, PathBuf}, process::{Command, Stdio},
    sync::mpsc, thread::{self, JoinHandle},
};
use winit::window::Window;

struct Job {
    worker: JoinHandle<Result<PathBuf, String>>,
    started: mpsc::Receiver<PathBuf>,
    clear_before: Option<u64>,
}

#[derive(Default)]
pub(crate) struct BuildState {
    job: Option<Job>,
    output: Option<PathBuf>,
    browse_requested: bool,
    pub(crate) status: String,
}

impl Drop for BuildState {
    fn drop(&mut self) {
        // Normal project switches and exits poll first. An OS event-loop shutdown
        // can bypass them: finish reaping the CLI before releasing project state.
        if let Some(job) = self.job.take() { let _ = job.worker.join(); }
    }
}

impl BuildState {
    pub(crate) fn running(&self) -> bool { self.job.is_some() }
    pub(crate) fn request_folder(&mut self) { self.browse_requested = cfg!(windows) && !self.running(); }

    pub(crate) fn output_parent<'a>(&'a self, project: &'a Path) -> Option<&'a Path> {
        self.output.as_deref().or_else(|| project.parent())
    }
}

pub(crate) fn blocked(state: &EditorState) -> Option<&str> {
    if state.player_build.running() { return Some(&state.player_build.status); }
    if state.is_playing { return Some("Stop Play mode before building."); }
    if state.scene_dirty { return Some("Save the active scene before building."); }
    if state.mixer.dirty() || state.audio.draft.as_ref().is_some_and(|draft| draft.dirty()) {
        return Some("Save or discard pending audio edits before building.");
    }
    if state.input_actions.panel.borrow().is_dirty() {
        return Some("Save or discard pending Input Actions before building.");
    }
    if state.sprite_import.as_ref().is_some_and(|draft| draft.dirty())
        || state.sprite_atlas.as_ref().is_some_and(|draft| draft.dirty() || draft.packing())
        || state.tile_normal_draft.as_ref().is_some_and(|draft| draft.dirty())
        || state.font_import.dirty_under(&state.project_root)
        || crate::localization_table_ui::dirty_under(state, &state.project_root)
    {
        return Some("Finish imports and apply or revert asset edits before building.");
    }
    if let Some(reason) = state.build_scenes.blocked() { return Some(reason); }
    if state.build_target == BuildTarget::WindowsX64 && !cfg!(all(windows, target_arch = "x86_64")) {
        return Some("Windows x64 packaging requires a Windows x64 editor.");
    }
    None
}

fn report(state: &mut EditorState, level: &'static str, message: String) {
    state.log(level, message.clone());
    state.player_build.status = message;
}

pub(crate) fn wait_before_leave(state: &mut EditorState) -> bool {
    finish(state);
    if !state.player_build.running() { return false; }
    state.active_modal = ActiveModal::BuildSettings;
    report(state, "WARN", "Build in progress. Wait for it to finish before switching projects or closing the editor.".into());
    true
}

pub(crate) fn poll(state: &mut EditorState, window: Option<&Window>) {
    finish(state);
    if std::mem::take(&mut state.player_build.browse_requested)
        && state.active_modal == ActiveModal::BuildSettings && !state.player_build.running()
        && let Some(window) = window
    {
        match crate::external_project_ui::browse_build_parent(window) {
            Ok(Some(parent)) => match validate_parent(&state.project_root, &parent) {
                Ok(parent) => state.player_build.output = Some(to_display_path(&parent)),
                Err(error) => report(state, "ERROR", error),
            },
            Ok(None) => {}
            Err(error) => report(state, "ERROR", error),
        }
    }
}

fn finish(state: &mut EditorState) {
    let Some(job) = state.player_build.job.as_mut() else { return; };
    // Check the worker first so a fast failure after spawn cannot race past the start message.
    let finished = job.worker.is_finished();
    if let Ok(path) = job.started.try_recv() {
        if let Some(checkpoint) = job.clear_before.take() {
            state.clear_console_before(checkpoint);
        }
        state.player_build.status = "Building Player…".into();
        state.log("INFO", format!("Player build log: {}", to_display_path(&path).display()));
    }
    if !finished { return; }
    let job = state.player_build.job.take().expect("finished Player build");
    match job.worker.join() {
        Ok(Ok(path)) => report(state, "INFO", format!("Built Player: {}", to_display_path(&path).display())),
        Ok(Err(error)) => report(state, "ERROR", format!("Player build failed: {error}")),
        Err(_) => report(state, "ERROR", "Player build worker stopped unexpectedly.".into()),
    }
}

pub(crate) fn start(state: &mut EditorState) {
    if state.active_modal != ActiveModal::BuildSettings || state.player_build.running() { return; }
    if let Some(reason) = blocked(state) {
        let reason = reason.to_owned();
        report(state, "WARN", reason);
        return;
    }
    let Some(parent) = state.player_build.output_parent(&state.project_root).map(Path::to_owned) else {
        report(state, "ERROR", "Choose an output folder outside the project.".into());
        return;
    };
    let (manifest, scenes) = state.build_scenes.saved_build_inputs();
    let request = Request { project: state.project_root.clone(), parent, manifest, scenes,
        target: state.build_target, development: state.build_dev };
    let (sender, started) = mpsc::channel();
    let clear_before = state.console_clear_on_build.then(|| state.console_checkpoint());
    let label = format!("Preparing {} build from the saved scenes…", request.target.cli_name());
    match thread::Builder::new().name("player-build".into()).spawn(move || request.run(sender)) {
        Ok(worker) => {
            state.player_build.job = Some(Job { worker, started, clear_before });
            report(state, "INFO", label);
        }
        Err(error) => report(state, "ERROR", format!("Could not start Player build: {error}")),
    }
}

struct Request {
    project: PathBuf,
    parent: PathBuf,
    manifest: Vec<u8>,
    scenes: Vec<ProjectSceneEntry>,
    target: BuildTarget,
    development: bool,
}

impl Request {
    fn run(self, started: mpsc::Sender<PathBuf>) -> Result<PathBuf, String> {
        let root = self.project.canonicalize().map_err(|e| e.to_string())?;
        let editor = std::env::current_exe().map_err(|e| e.to_string())?;
        // Cargo runs the integration probe from <profile>/deps. Exercise the same
        // resolver against the actual editor in the parent profile directory.
        #[cfg(test)]
        let editor = match editor.parent().filter(|p| p.ends_with("deps")).and_then(Path::parent) {
            Some(profile) => profile.join(format!("me-editor{}", std::env::consts::EXE_SUFFIX)),
            None => editor,
        };
        let cli = resolve_cli(&editor)?;
        if self.target == BuildTarget::WindowsX64 {
            package::require_x64_player(&cli.with_file_name("me-player.exe"))?;
        }
        let parent = validate_parent(&root, &self.parent)?;
        let directory = reserve_directory(&parent, &root, self.target)?;
        let log_path = directory.join("build.log");
        let output = directory.join("Player");
        let log = File::create_new(&log_path).map_err(|e| format!("{}: {e}", log_path.display()))?;
        let stderr = log.try_clone().map_err(|e| e.to_string())?;
        let inputs = inputs::Snapshot::capture(&root, &directory, &self.manifest, &self.scenes)?;
        let pending = me_project::StagingDir::new(&directory).map_err(|e| e.to_string())?;
        let staged = pending.path().join("Player");
        let mut command = self.command(&cli, &root, inputs.path(), &staged);
        command.stdin(Stdio::null()).stdout(log).stderr(stderr);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000); // CREATE_NO_WINDOW
        }
        let mut child = command.spawn().map_err(|e| format!("Could not launch {}: {e}", cli.display()))?;
        let _ = started.send(log_path.clone());
        let status = child.wait().map_err(|e| format!("Could not wait for {}: {e}", cli.display()))?;
        if !status.success() {
            return Err(format!("{status}: {} (log: {})", diagnostic_tail(&log_path), to_display_path(&log_path).display()));
        }
        let artifact = package::verify(&staged, self.target, self.development, &self.scenes)
            .map_err(|e| format!("{e} (log: {})", to_display_path(&log_path).display()))?;
        let staged_root = staged.canonicalize().map_err(|e| e.to_string())?;
        let relative = artifact.strip_prefix(&staged_root).map_err(|e| e.to_string())?;
        inputs.publish(&root, &staged, &output)
            .map_err(|e| format!("{e} (log: {})", to_display_path(&log_path).display()))?;
        Ok(output.join(relative))
    }

    fn command(&self, cli: &Path, project: &Path, inputs: &Path, output: &Path) -> Command {
        let mut command = Command::new(cli);
        // CLI toolchain probes inherit a trusted working directory, never the game project.
        command.current_dir(cli.parent().expect("absolute CLI path"))
            .arg("editor-build").arg(inputs).arg(project).args(["--target", self.target.cli_name()]).arg("--out").arg(output);
        if self.target.supports_profile() {
            command.arg(if self.development { "--debug" } else { "--release" });
        }
        // All targets read the saved ordered scene list and use its first enabled entry.
        command
    }
}

fn resolve_cli(editor: &Path) -> Result<PathBuf, String> {
    let editor = editor.canonicalize().map_err(|e| e.to_string())?;
    let installed = editor.parent().ok_or("Editor installation directory is unavailable.")?;
    let filename = format!("me-cli{}", std::env::consts::EXE_SUFFIX);
    let directory = if installed.ends_with("target/editor-quick") {
        let target = installed.parent().ok_or("Quick-start editor target directory is unavailable.")?;
        let engine = target.parent().ok_or("Quick-start engine directory is unavailable.")?;
        if !engine.join("crates/me-editor/Cargo.toml").is_file() || !engine.join("crates/me-cli/Cargo.toml").is_file() {
            return Err("Cannot identify the engine workspace for the quick-start editor.".into());
        }
        target.join("debug")
    } else {
        installed.to_owned()
    };
    let candidate = directory.join(filename);
    let resolved = candidate.canonicalize().map_err(|e| format!("Install the matching me-cli at {}: {e}", to_display_path(&candidate).display()))?;
    if resolved != candidate || !resolved.is_file() {
        return Err(format!("Expected a regular installed CLI at {}.", to_display_path(&candidate).display()));
    }
    Ok(resolved)
}

fn validate_parent(project: &Path, parent: &Path) -> Result<PathBuf, String> {
    let root = project.canonicalize().map_err(|e| e.to_string())?;
    let parent = parent.canonicalize().map_err(|e| format!("Output folder {}: {e}", parent.display()))?;
    if !parent.is_dir() || parent.starts_with(&root) {
        return Err("Choose an existing output folder outside the project.".into());
    }
    Ok(parent)
}

fn reserve_directory(parent: &Path, project: &Path, target: BuildTarget) -> Result<PathBuf, String> {
    let name = project.file_name().unwrap_or_default().to_string_lossy();
    let id = me_project::unique_id().map_err(|e| e.to_string())?;
    let directory = parent.join(format!("{name}-{}-{id}", target.cli_name()));
    fs::create_dir(&directory).map_err(|e| format!("{}: {e}", to_display_path(&directory).display()))?;
    Ok(directory)
}

fn diagnostic_tail(path: &Path) -> String {
    let read = || -> io::Result<String> {
        let mut file = File::open(path)?;
        let offset = file.metadata()?.len().saturating_sub(8192);
        file.seek(SeekFrom::Start(offset))?;
        let mut bytes = Vec::new();
        file.take(8192).read_to_end(&mut bytes)?;
        let text = String::from_utf8_lossy(&bytes);
        let mut lines: Vec<_> = text.lines().rev().filter(|line| !line.trim().is_empty()).take(3).collect();
        lines.reverse();
        Ok(lines.join(" ").chars().take(700).collect())
    };
    read().unwrap_or_default()
}
