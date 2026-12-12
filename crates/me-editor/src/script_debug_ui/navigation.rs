use crate::{inspector_panel::{script_assets, script_console}, state::EditorState};
use me_script::SourceLocation;
use std::{io, path::{Component, Path, PathBuf}, process::{Child, Command, Stdio}};

pub(crate) fn source_file(state: &EditorState, path: &str) -> Option<(PathBuf, String)> {
    if path.chars().any(char::is_control) { return None; }
    let supplied = Path::new(path);
    if supplied.components().any(|part| matches!(part, Component::ParentDir) || matches!(part, Component::Normal(name) if name.to_string_lossy().contains(':'))) { return None; }
    let root = state.project_root.canonicalize().ok()?;
    let assets = state.assets_root.canonicalize().ok()?;
    if !assets.starts_with(&root) { return None; }
    let filename = if supplied.is_absolute() { supplied.to_owned() } else { root.join(supplied) }.canonicalize().ok()?;
    if !filename.starts_with(&assets) || !filename.is_file() || !script_assets::is_script(&filename) { return None; }
    let relative = filename.strip_prefix(root).ok()?.to_str()?.replace('\\', "/");
    Some((display_path(filename), relative))
}

#[cfg(windows)]
fn display_path(path: PathBuf) -> PathBuf {
    let Some(path_text) = path.to_str() else { return path };
    if let Some(unc) = path_text.strip_prefix(r"\\?\UNC\") { return PathBuf::from(format!(r"\\{unc}")); }
    if let Some(local) = path_text.strip_prefix(r"\\?\") { return PathBuf::from(local); }
    path
}

#[cfg(not(windows))]
fn display_path(path: PathBuf) -> PathBuf { path }

pub(super) fn open_project(state: &mut EditorState) {
    let result = state.project_root.canonicalize().and_then(|path| spawn_code(&[display_path(path).as_os_str()]));
    state.status_message = match result {
        Ok(()) => "Opened project in VS Code".into(),
        Err(error) => format!("Could not open project in VS Code · {error}"),
    };
}

pub(crate) fn open_source(state: &mut EditorState, location: &SourceLocation) {
    open_source_with(state, location, spawn_code, open_associated, script_console::copy_clipboard);
}

/// Open plain text without a line jump, shell command string or clipboard side effect.
pub(crate) fn edit_text_file(path: &Path) -> bool {
    let path = display_path(path.to_owned());
    spawn_code(&["--reuse-window".as_ref(), path.as_os_str()]).is_ok() || open_associated(&path)
}

pub(crate) fn open_source_with(
    state: &mut EditorState, location: &SourceLocation, code: impl FnOnce(&[&std::ffi::OsStr]) -> io::Result<()>,
    fallback: impl FnOnce(&Path) -> bool, copy: impl FnOnce(&str) -> bool,
) {
    let Some((path, relative)) = source_file(state, &location.script_path) else {
        state.status_message = format!("Source file missing or outside project assets ({})", location.script_path);
        return;
    };
    let line = location.line.max(1);
    let col = location.col.max(1);
    let mut target = path.as_os_str().to_owned();
    target.push(format!(":{line}:{col}"));
    if code(&["--reuse-window".as_ref(), "--goto".as_ref(), &target]).is_ok() {
        state.status_message = format!("Opened {relative}:{line}:{col} in VS Code");
        return;
    }
    let label = if location.col == 0 { format!("{relative}:{line} (col ?)") } else { format!("{relative}:{line}:{col}") };
    let copied = copy(&label);
    if copied { state.clipboard_text = label.clone(); }
    let result = fallback(&path);
    let copy_status = if copied { format!("copied {label}") } else { format!("source location {label}; system clipboard unavailable") };
    state.status_message = if result {
        format!("Opened {} ({copy_status}; install VS Code 'code' CLI for line jump)", path.file_name().unwrap_or_default().to_string_lossy())
    } else { format!("Could not open source ({copy_status})") };
}

pub(super) fn copy(state: &mut EditorState, text: &str) {
    state.clipboard_text = text.into();
    state.status_message = if script_console::copy_clipboard(text) { format!("Copied {text}") } else { "System clipboard unavailable".into() };
}

fn reap(mut child: Child) { std::thread::spawn(move || { let _ = child.wait(); }); }

fn spawn_code(args: &[&std::ffi::OsStr]) -> io::Result<()> {
    let exe = code_executable().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "VS Code 'code' CLI unavailable"))?;
    let mut command = Command::new(exe);
    #[cfg(windows)]
    if let Some(cli) = Path::new(command.get_program()).parent().map(|parent| parent.join("resources/app/out/cli.js")).filter(|path| path.is_file()) {
        command.env("ELECTRON_RUN_AS_NODE", "1").arg(cli);
    }
    let child = command.args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()?;
    reap(child);
    Ok(())
}

#[cfg(windows)]
fn code_executable() -> Option<PathBuf> {
    // The VS Code Windows package puts code.cmd in PATH. Run its actual executable directly.
    std::env::split_paths(&std::env::var_os("PATH")?).filter(|dir| dir.is_absolute()).find_map(|dir| {
        let exe = if dir.join("code.cmd").is_file() { dir.join("../Code.exe") } else { dir.join("Code.exe") };
        exe.is_file().then_some(exe)
    })
}

#[cfg(not(windows))]
fn code_executable() -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?).filter(|dir| dir.is_absolute()).map(|dir| dir.join("code")).find(|path| path.is_file())
}

#[cfg(windows)]
fn open_associated(path: &Path) -> bool {
    // A Windows .js Open verb can execute the source through WSH. Use its Edit verb.
    script_assets::open_windows_editor(path) || Command::new("notepad.exe").arg(path).spawn().map(reap).is_ok()
}

#[cfg(not(windows))]
fn open_associated(path: &Path) -> bool {
    let opener = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    Command::new(opener).arg(path).spawn().map(reap).is_ok()
}
