//! Build only on an explicit user command. The worker owns the CLI through exit and
//! validates the published package before the UI can report success.
mod desktop;
mod inputs;
mod package;
pub(crate) mod windows;
#[cfg(test)]
mod tests;

use crate::state::{ActiveModal, BuildTarget, EditorState};
use me_project::{ProjectSceneEntry, cache_paths::to_display_path};
use std::{
    fs::{self, File}, io::{self, Read, Seek, SeekFrom},
    path::{Path, PathBuf}, process::{Child, Command, Stdio},
    sync::{Arc, Mutex, atomic::{AtomicBool, Ordering}, mpsc},
    thread::{self, JoinHandle},
    time::Duration,
};
use winit::window::Window;

#[derive(Clone, Default)]
struct CancelHandle {
    cancelled: Arc<AtomicBool>,
    child: Arc<Mutex<Option<Child>>>,
}

impl CancelHandle {
    fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
        let mut guard = self.child.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(child) = guard.as_mut() {
            let _ = child.kill();
        }
    }

    fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }
}

struct Job {
    worker: JoinHandle<Result<PathBuf, BuildFailure>>,
    started: mpsc::Receiver<PathBuf>,
    cancel: CancelHandle,
    clear_before: Option<u64>,
    project: PathBuf,
    target: BuildTarget,
}

struct PublishedPlayer {
    project: PathBuf,
    target: BuildTarget,
    path: PathBuf,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum WebEnginePreset {
    #[default]
    Auto,
    Full,
    Game3d,
    Game2d,
    MinimalScene,
}

impl WebEnginePreset {
    pub(crate) fn slug(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Full => "full",
            Self::Game3d => "game-3d",
            Self::Game2d => "game-2d",
            Self::MinimalScene => "minimal-scene",
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Auto => "Preset: Auto (Pruned)",
            Self::Full => "Preset: Full",
            Self::Game3d => "Preset: 3D Lite",
            Self::Game2d => "Preset: 2D Lite",
            Self::MinimalScene => "Preset: Minimal",
        }
    }

    pub(crate) fn next(self) -> Self {
        match self {
            Self::Auto => Self::Full,
            Self::Full => Self::Game3d,
            Self::Game3d => Self::Game2d,
            Self::Game2d => Self::MinimalScene,
            Self::MinimalScene => Self::Auto,
        }
    }
}

#[derive(Default)]
pub(crate) struct BuildState {
    job: Option<Job>,
    output: Option<PathBuf>,
    web_single_js: bool,
    web_preset: WebEnginePreset,
    windows: windows::Ui,
    browse_requested: bool,
    log_path: Option<PathBuf>,
    published: Option<PublishedPlayer>,
    hint: Option<String>,
    pub(crate) status: String,
}

struct BuildFailure {
    message: String,
    hint: Option<String>,
    details: Option<String>,
}

impl From<String> for BuildFailure {
    fn from(message: String) -> Self { Self { message, hint: None, details: None } }
}

impl From<&str> for BuildFailure {
    fn from(message: &str) -> Self { message.to_owned().into() }
}

impl BuildFailure {
    fn with_hint(message: impl Into<String>, hint: impl Into<String>) -> Self {
        Self { message: message.into(), hint: Some(hint.into()), details: None }
    }

    fn at_stage(message: &str, hint: &str, details: String) -> Self {
        Self { details: Some(details), ..Self::with_hint(message, hint) }
    }

    fn cli_failed(path: &Path, target: BuildTarget, status: impl std::fmt::Display) -> Self {
        let (code, hint) = read_cli_diagnostic(path).unwrap_or_else(|| (
            "BuildProcessFailed".into(),
            "Check the full build log for the first tool or project failure before retrying.".into(),
        ));
        Self::with_hint(format!("[{code}] {} ({status})", target.label()), hint)
    }
}

impl Drop for BuildState {
    fn drop(&mut self) {
        // Normal project switches and exits poll first. An OS event-loop shutdown
        // can bypass them: terminate any in-flight CLI before releasing project state.
        if let Some(job) = self.job.take() {
            job.cancel.cancel();
            let _ = job.worker.join();
        }
    }
}

impl BuildState {
    pub(crate) fn running(&self) -> bool { self.job.is_some() }
    pub(crate) fn web_single_js(&self) -> bool { self.web_single_js }
    pub(crate) fn web_preset(&self) -> WebEnginePreset { self.web_preset }
    pub(crate) fn can_choose_output(&self) -> bool { (cfg!(windows) || me_platform::dialog::SUPPORTED) && !self.running() }
    pub(crate) fn request_folder(&mut self) { self.browse_requested = self.can_choose_output(); }
    pub(crate) fn has_log(&self) -> bool { self.log_path.is_some() }
    pub(crate) fn hint(&self) -> Option<&str> { self.hint.as_deref() }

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
        || crate::inspector_panel::tile_inspector_actions::has_dirty(state)
        || state.font_import.dirty_under(&state.project_root)
        || crate::localization_table_ui::dirty_under(state, &state.project_root)
    {
        return Some("Finish imports and apply or revert asset edits before building.");
    }
    if let Some(reason) = state.build_scenes.blocked() { return Some(reason); }
    if state.build_target == BuildTarget::WebWasm && let Some(reason) = state.build_scenes.web_startup_issue() { return Some(reason); }
    state.build_target.host_issue()
}

pub(crate) fn select_target(state: &mut EditorState, target: BuildTarget) {
    if state.build_target != target {
        windows::cancel_name(state);
        state.build_target = target;
        if state.player_build.published.take().is_some() {
            state.player_build.status.clear();
        }
    }
}

pub(crate) fn toggle_web_single_js(state: &mut EditorState) {
    if state.active_modal != ActiveModal::BuildSettings || state.build_target != BuildTarget::WebWasm || state.player_build.running() { return; }
    let build = &mut state.player_build;
    build.web_single_js = !build.web_single_js;
    build.status.clear();
    build.hint = None;
}

pub(crate) fn cycle_web_preset(state: &mut EditorState) {
    if state.active_modal != ActiveModal::BuildSettings || state.build_target != BuildTarget::WebWasm || state.player_build.running() { return; }
    let build = &mut state.player_build;
    build.web_preset = build.web_preset.next();
    build.status.clear();
    build.hint = None;
}

pub(crate) fn published_player(state: &EditorState) -> Option<&Path> {
    if state.player_build.running() { return None; }
    let published = state.player_build.published.as_ref()?;
    (published.project == state.project_root && published.target == state.build_target).then_some(published.path.as_path())
}

fn report(state: &mut EditorState, level: &'static str, message: String) {
    state.log(level, message.clone());
    state.player_build.status = message;
    state.player_build.hint = None;
}

fn report_failure(state: &mut EditorState, error: BuildFailure) {
    state.player_build.published = None;
    let status = format!("Player build failed: {}", error.message);
    let mut message = status.clone();
    if let Some(hint) = &error.hint {
        message.push('\n');
        message.push_str(hint);
    }
    if let Some(path) = &state.player_build.log_path {
        message.push_str("\nBuild log: ");
        message.push_str(&to_display_path(path).to_string_lossy());
    }
    if let Some(details) = &error.details {
        message.push('\n');
        message.push_str(details);
    }
    state.log("ERROR", message);
    state.player_build.status = status;
    state.player_build.hint = error.hint;
}

pub(crate) fn copy_log_path(state: &mut EditorState) {
    if state.active_modal != ActiveModal::BuildSettings { return; }
    let Some(path) = &state.player_build.log_path else { return; };
    let text = to_display_path(path).to_string_lossy().into_owned();
    if crate::inspector_panel::script_console::copy_clipboard(&text) {
        state.clipboard_text = text;
        state.log("INFO", "Copied Player build log path.");
    } else {
        state.log("WARN", "Could not copy the Player build log path. See the build log entry in Console.");
    }
}

fn published_path_for_action(state: &mut EditorState) -> Option<PathBuf> {
    if state.active_modal != ActiveModal::BuildSettings { return None; }
    let path = published_player(state)?.to_owned();
    let exists = if state.build_target == BuildTarget::MacOs { path.is_dir() } else { path.is_file() };
    if !exists {
        state.player_build.published = None;
        report(state, "WARN", format!("Built Player is missing: {}", to_display_path(&path).display()));
        return None;
    }
    Some(path)
}

pub(crate) fn reveal_player(state: &mut EditorState) {
    let Some(path) = published_path_for_action(state) else { return; };
    match crate::asset_db::file_actions::reveal_in_file_manager(&path) {
        Ok(()) => state.log("INFO", "Requested file manager for the built Player."),
        Err(error) => state.log("WARN", format!("Could not open file manager: {error}")),
    }
}

pub(crate) fn launch_player(state: &mut EditorState) {
    let target = state.build_target;
    if !matches!(target, BuildTarget::Linux | BuildTarget::MacOs) || target.host_issue().is_some() { return; }
    let Some(path) = published_path_for_action(state) else { return; };
    let Some(mut command) = desktop::launch_command(target, &path) else { return; };
    let executable = if target == BuildTarget::MacOs { path.join(desktop::MAC_PLAYER) } else { path.clone() };
    let launch = desktop::require_executable(&executable).and_then(|_| command.stdin(Stdio::null()).spawn().map_err(|error| error.to_string()));
    match launch {
        Ok(mut child) => {
            thread::spawn(move || { let _ = child.wait(); });
            state.log("INFO", format!("Requested Player launch: {}", to_display_path(&path).display()));
        }
        Err(error) => report(state, "WARN", format!("Could not launch Player {}: {error}", to_display_path(&path).display())),
    }
}

pub(crate) fn copy_player_path(state: &mut EditorState) {
    let Some(path) = published_path_for_action(state) else { return; };
    let text = to_display_path(&path).to_string_lossy().into_owned();
    if crate::inspector_panel::script_console::copy_clipboard(&text) {
        state.clipboard_text = text;
        state.log("INFO", "Copied built Player path.");
    } else {
        state.log("WARN", "Could not copy the built Player path to the system clipboard.");
    }
}

pub(crate) fn wait_before_leave(state: &mut EditorState) -> bool {
    finish(state);
    if !state.player_build.running() { return false; }
    state.active_modal = ActiveModal::BuildSettings;
    report(state, "WARN", "Build in progress. Wait for it to finish before switching projects or closing the editor.".into());
    true
}

pub(crate) fn poll(state: &mut EditorState, window: Option<&Window>) {
    poll_with_picker(state, || window.map_or(Ok(None), crate::external_project_ui::browse_directory));
    windows::poll(state, window);
}

fn poll_with_picker(state: &mut EditorState, choose: impl FnOnce() -> Result<Option<PathBuf>, String>) {
    finish(state);
    if std::mem::take(&mut state.player_build.browse_requested)
        && state.active_modal == ActiveModal::BuildSettings && !state.player_build.running()
    {
        match choose() {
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
        state.player_build.log_path = Some(path);
    }
    if !finished { return; }
    let job = state.player_build.job.take().expect("finished Player build");
    match job.worker.join() {
        Ok(Ok(path)) => {
            let message = format!("Built Player: {}", to_display_path(&path).display());
            if job.target.is_desktop() && (job.target != state.build_target || job.project != state.project_root) {
                state.log("INFO", message);
                state.player_build.status.clear();
                state.player_build.hint = None;
            } else {
                if job.target.is_desktop() {
                    state.player_build.published = Some(PublishedPlayer { project: job.project, target: job.target, path });
                }
                report(state, "INFO", message);
            }
        }
        Ok(Err(error)) => report_failure(state, error),
        Err(_) => report_failure(state, BuildFailure::with_hint("Build worker stopped unexpectedly.",
            "Check the build log if available, then reopen Build Settings and retry.")),
    }
}

pub(crate) fn open(state: &mut EditorState) {
    windows::open(state);
    crate::build_scenes::open(state, ActiveModal::BuildSettings);
}

pub(crate) fn start(state: &mut EditorState) {
    if state.active_modal != ActiveModal::BuildSettings || state.player_build.running() { return; }
    if !windows::commit_name(state) { return; }
    state.player_build.published = None;
    if let Some(reason) = blocked(state) {
        let reason = reason.to_owned();
        report(state, "WARN", reason);
        return;
    }
    state.player_build.log_path = None;
    let Some(parent) = state.player_build.output_parent(&state.project_root).map(Path::to_owned) else {
        report(state, "ERROR", "Choose an output folder outside the project.".into());
        return;
    };
    let (manifest, scenes) = state.build_scenes.saved_build_inputs();
    let request = Request { project: state.project_root.clone(), parent, manifest, scenes,
        target: state.build_target, development: state.build_dev, single_js: state.build_target == BuildTarget::WebWasm && state.player_build.web_single_js,
        web_preset: state.player_build.web_preset, windows: state.player_build.windows.settings.clone() };
    let project = request.project.clone();
    let target = request.target;
    let (sender, started) = mpsc::channel();
    let cancel = CancelHandle::default();
    let worker_cancel = cancel.clone();
    let clear_before = state.console_auto_clear.build.then(|| state.console_checkpoint());
    let label = format!("Preparing {} build from the saved scenes…", request.target.cli_name());
    match thread::Builder::new().name("player-build".into()).spawn(move || request.run(sender, worker_cancel)) {
        Ok(worker) => {
            state.player_build.job = Some(Job { worker, started, cancel, clear_before, project, target });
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
    single_js: bool,
    web_preset: WebEnginePreset,
    windows: windows::Settings,
}

impl Request {
    fn run(self, started: mpsc::Sender<PathBuf>, cancel: CancelHandle) -> Result<PathBuf, BuildFailure> {
        let root = self.project.canonicalize().map_err(|e| e.to_string())?;
        let editor = std::env::current_exe().map_err(|e| e.to_string())?;
        // Cargo may put test binaries in <profile>/deps or <profile>/build/<package>/<hash>/out.
        #[cfg(test)]
        let editor = match editor.ancestors().find(|p| p.ends_with("deps") || p.ends_with("build")).and_then(Path::parent) {
            Some(profile) => profile.join(format!("me-editor{}", std::env::consts::EXE_SUFFIX)),
            None => editor,
        };
        let cli = resolve_cli(&editor).map_err(|error| {
            BuildFailure::at_stage("[BuildCliUnavailable] The Player build CLI is unavailable.",
                "Install or rebuild the Editor and CLI from the same engine version.", error)
        })?;
        if self.target == BuildTarget::WindowsX64 {
            self.windows.validate().map_err(|error| {
                BuildFailure::at_stage("[WindowsBuildOptionsInvalid] The Windows export settings are invalid.",
                    "Review the EXE name, Player and runtime DLL selections in Build Settings.", error)
            })?;
            let default_player = cli.with_file_name(windows::DEFAULT_EXE);
            let player = self.windows.player.as_deref().unwrap_or(&default_player);
            package::require_x64_player(player).map_err(|error| {
                BuildFailure::at_stage("[WindowsPlayerUnavailable] The Windows Player is missing or invalid.",
                    "Choose a Windows x64 Player executable or install me-player.exe beside me-cli.exe.", error)
            })?;
        } else if self.target.is_desktop() {
            desktop::require_executable(&cli).map_err(|error| {
                BuildFailure::at_stage("[BuildCliUnavailable] The Player build CLI cannot be executed.",
                    "Install an executable me-cli matching this Editor version.", error)
            })?;
            desktop::require_executable(&cli.with_file_name(desktop::PLAYER)).map_err(|error| {
                BuildFailure::at_stage("[DesktopPlayerUnavailable] The desktop Player is missing or invalid.",
                    "Install an executable me-player for this platform and architecture beside me-cli.", error)
            })?;
        }
        if cancel.is_cancelled() { return Err("Player build cancelled.".into()); }
        let parent = validate_parent(&root, &self.parent)?;
        let creator_prepared = if self.target.is_desktop() {
            // Compile before freezing Build inputs. The generated scripts and sidecars are part of that snapshot.
            me_project::creator_scripts::compile_if_enabled(&root).map_err(|error| {
                BuildFailure::at_stage(&format!("[{}] Creator compatibility script compilation failed.", error.code),
                    "Check the CreatorScripts configuration, compiler installation and diagnostics in Console before retrying.", error.to_string())
            })?
        } else { false };
        let directory = reserve_directory(&parent, &root, self.target).map_err(|error| {
            BuildFailure::at_stage("[BuildOutputUnavailable] Could not create a build folder.",
                "Choose a writable output folder outside the project.", error)
        })?;
        let log_path = directory.join("build.log");
        let output_name = desktop::output_name(self.target);
        let output = directory.join(output_name);
        let capture = match self.target {
            BuildTarget::WindowsX64 | BuildTarget::Linux | BuildTarget::MacOs => inputs::Snapshot::capture_desktop,
            BuildTarget::WebWasm => inputs::Snapshot::capture_web,
            BuildTarget::AndroidApk => inputs::Snapshot::capture,
        };
        let inputs = capture(&root, &directory, &self.manifest, &self.scenes)
            .map_err(|error| BuildFailure::at_stage("[BuildInputsUnavailable] Could not capture the saved build inputs.",
                "Check the scene list, save any edits, and reopen Build Settings before retrying.", error))?;
        if self.target.is_desktop()
            && me_project::creator_scripts::enabled(&root).map_err(|error| error.to_string())? != creator_prepared
        {
            return Err(BuildFailure::with_hint("[BuildInputsUnavailable] Creator script settings changed while preparing Build.",
                "Retry the build so the script compilation and captured inputs use the same settings."));
        }
        let pending = me_project::StagingDir::new(&directory).map_err(|e| e.to_string())?;
        let staged = pending.path().join(output_name);
        let mut command = self.command(&cli, &root, inputs.path(), &staged);
        let log = File::create_new(&log_path).map_err(|e| format!("{}: {e}", log_path.display()))?;
        let stderr = log.try_clone().map_err(|e| e.to_string())?;
        command.stdin(Stdio::null()).stdout(log).stderr(stderr);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000); // CREATE_NO_WINDOW
        }
        if cancel.is_cancelled() { return Err("Player build cancelled.".into()); }
        let spawned = command.spawn().map_err(|e| format!("Could not launch {}: {e}", cli.display()))?;
        {
            let mut guard = cancel.child.lock().unwrap_or_else(|e| e.into_inner());
            if cancel.is_cancelled() {
                let mut spawned = spawned;
                let _ = spawned.kill();
                let _ = spawned.wait();
                return Err("Player build cancelled.".into());
            }
            *guard = Some(spawned);
        }
        let _ = started.send(log_path.clone());
        let status = loop {
            let waited = {
                let mut guard = cancel.child.lock().unwrap_or_else(|e| e.into_inner());
                match guard.as_mut() {
                    Some(child) => child.try_wait(),
                    None => break Err("Player build cancelled.".into()),
                }
            };
            match waited {
                Ok(Some(status)) => {
                    let mut guard = cancel.child.lock().unwrap_or_else(|e| e.into_inner());
                    let _ = guard.take();
                    break Ok(status);
                }
                Ok(None) => {
                    if cancel.is_cancelled() {
                        let mut guard = cancel.child.lock().unwrap_or_else(|e| e.into_inner());
                        if let Some(mut child) = guard.take() {
                            let _ = child.kill();
                            let _ = child.wait();
                        }
                        break Err("Player build cancelled.".into());
                    }
                    thread::sleep(Duration::from_millis(50));
                }
                Err(e) => {
                    let mut guard = cancel.child.lock().unwrap_or_else(|e| e.into_inner());
                    let _ = guard.take();
                    break Err(format!("Could not wait for {}: {e}", cli.display()));
                }
            }
        }?;
        if cancel.is_cancelled() { return Err("Player build cancelled.".into()); }
        if !status.success() {
            return Err(BuildFailure::cli_failed(&log_path, self.target, status));
        }
        let artifact = package::verify(&staged, self.target, self.development, self.single_js, &self.scenes, &self.windows)
            .map_err(|error| BuildFailure::at_stage("[BuildArtifactInvalid] The CLI produced an incomplete or invalid Player package.",
                "Check the package step in the build log and verify that the CLI matches the Editor version.", error))?;
        let staged_root = staged.canonicalize().map_err(|e| e.to_string())?;
        let relative = artifact.strip_prefix(&staged_root).map_err(|e| e.to_string())?;
        inputs.publish(&root, &staged, &output)
            .map_err(|error| BuildFailure::at_stage("[BuildPublishFailed] Could not publish the Player package.",
                "Check that the saved build inputs are current and the output folder is writable before retrying.", error))?;
        Ok(if relative.as_os_str().is_empty() { output } else { output.join(relative) })
    }

    fn command(&self, cli: &Path, project: &Path, inputs: &Path, output: &Path) -> Command {
        let mut command = Command::new(cli);
        // CLI toolchain probes inherit a trusted working directory, never the game project.
        command.current_dir(cli.parent().expect("absolute CLI path"))
            .arg("editor-build").arg(inputs).arg(project).args(["--target", self.target.cli_name()]);
        if self.single_js {
            command.args(["--single-js", "--out"]).arg(output.join(package::SINGLE_JS_FILE));
        } else {
            command.arg("--out").arg(output);
        }
        if self.target == BuildTarget::WebWasm {
            command.args(["--preset", self.web_preset.slug()]);
        }
        if self.target == BuildTarget::WindowsX64 { self.windows.args(&mut command); }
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

fn read_cli_diagnostic(path: &Path) -> Option<(String, String)> {
    let read_tail = || -> io::Result<Vec<u8>> {
        const TAIL_BYTES: u64 = 8192;
        let mut file = File::open(path)?;
        let offset = file.metadata()?.len().saturating_sub(TAIL_BYTES);
        file.seek(SeekFrom::Start(offset))?;
        let mut bytes = Vec::new();
        file.take(TAIL_BYTES).read_to_end(&mut bytes)?;
        Ok(bytes)
    };
    let bytes = read_tail().ok()?;
    // Only the final CLI record is intended for the UI. Earlier lines can
    // contain compiler output, tool arguments, or arbitrary project filenames.
    let last = bytes.rsplit(|byte| *byte == b'\n').map(|line| line.trim_ascii())
        .find(|line| !line.is_empty())?;
    let record = last.strip_prefix(b"MENGINE_EDITOR_BUILD_ERROR ")?;
    let (code, hint): (String, String) = serde_json::from_slice(record).ok()?;
    let safe_code = !code.is_empty() && code.len() <= 80
        && code.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'));
    let safe_hint = !hint.trim().is_empty() && hint.chars().count() <= 512 && !hint.chars().any(char::is_control);
    (safe_code && safe_hint).then_some((code, hint))
}
