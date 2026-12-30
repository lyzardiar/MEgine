use crate::{inspector_panel::{script_assets, script_console}, state::EditorState};
use me_script::SourceLocation;
use std::{ffi::OsStr, io::{self, Read}, path::{Component, Path, PathBuf}, process::{Child, Command, Stdio}};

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

pub(super) fn creator_location(path: &str) -> bool {
    path.split_once('/').is_some_and(|(folder, _)| folder == me_project::creator_scripts::SOURCE_DIR)
}

fn creator_folder(relative: &str) -> bool {
    relative.split(['/', '\\']).find(|part| !part.is_empty() && *part != ".").is_some_and(|dir| {
        let source_dir = me_project::creator_scripts::SOURCE_DIR;
        if cfg!(windows) { dir.eq_ignore_ascii_case(source_dir) } else { dir == source_dir }
    })
}

pub(super) fn navigable_source(state: &EditorState, path: &str) -> Option<(PathBuf, String)> {
    if creator_location(path) {
        let file = crate::inspector_panel::script::creator_source::mapped_typescript(&state.project_root, path)?;
        return Some((display_path(file), path.to_owned()));
    }
    // Legacy projects can mount the whole project as assets. An alias or absolute
    // spelling must not bypass the checks on mapped Creator sources there.
    if Path::new(path).is_absolute() {
        let local = display_path(PathBuf::from(path));
        if let Ok(suffix) = local.strip_prefix(display_path(state.project_root.clone()))
            && suffix.to_str().is_some_and(creator_folder) { return None; }
    } else if creator_folder(path) { return None; }
    let (file, relative) = source_file(state, path)?;
    (!creator_folder(&relative)).then_some((file, relative))
}

#[cfg(windows)]
pub(crate) fn display_path(path: PathBuf) -> PathBuf {
    let Some(path_text) = path.to_str() else { return path };
    if let Some(unc) = path_text.strip_prefix(r"\\?\UNC\") { return PathBuf::from(format!(r"\\{unc}")); }
    if let Some(local) = path_text.strip_prefix(r"\\?\") { return PathBuf::from(local); }
    path
}

#[cfg(not(windows))]
pub(crate) fn display_path(path: PathBuf) -> PathBuf { path }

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

pub(crate) fn edit_project_text_file(project: &Path, path: &Path) -> bool {
    edit_project_text_file_with(project, path, |root, args| {
        reap(code_command(root)?.args(args).spawn()?);
        Ok(())
    }, open_associated)
}

fn edit_project_text_file_with(project: &Path, path: &Path, code: impl FnOnce(&Path, &[&OsStr]) -> io::Result<()>, fallback: impl FnOnce(&Path) -> bool) -> bool {
    let (Ok(root), Ok(file)) = (project.canonicalize(), path.canonicalize()) else { return false };
    if !root.is_dir() || !file.starts_with(&root) || !file.is_file() { return false; }
    let file = display_path(file);
    let result = if has_native_manifest(&root) {
        code(&root, &["--new-window".as_ref(), display_path(root.clone()).as_os_str(), file.as_os_str()])
    } else {
        code(&root, &["--reuse-window".as_ref(), file.as_os_str()])
    };
    result.is_ok() || fallback(&file)
}

fn has_native_manifest(root: &Path) -> bool {
    let Ok(mut manifest) = me_project::open_plain_file(&root.join(me_project::PROJECT_FILE), false, false) else { return false };
    let mut source = Vec::new();
    manifest.read_to_end(&mut source).is_ok() && me_project::ProjectManifest::from_ron_bytes(&source).is_ok()
}

pub(crate) fn open_source_with(
    state: &mut EditorState, location: &SourceLocation, code: impl FnOnce(&[&std::ffi::OsStr]) -> io::Result<()>,
    fallback: impl FnOnce(&Path) -> bool, copy: impl FnOnce(&str) -> bool,
) {
    let Some((path, relative)) = navigable_source(state, &location.script_path) else {
        state.status_message = if creator_location(&location.script_path) {
            format!("TypeScript source unavailable ({})", location.script_path)
        } else { format!("Source file missing or outside project assets ({})", location.script_path) };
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

pub(crate) fn reap(mut child: Child) { std::thread::spawn(move || { let _ = child.wait(); }); }

fn spawn_code(args: &[&std::ffi::OsStr]) -> io::Result<()> {
    let exe = code_executable().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "VS Code 'code' CLI unavailable"))?;
    let mut command = Command::new(exe);
    remove_copilot_env(&mut command);
    #[cfg(windows)]
    if let Some(cli) = Path::new(command.get_program()).parent().map(|parent| parent.join("resources/app/out/cli.js")).filter(|path| path.is_file()) {
        command.env("ELECTRON_RUN_AS_NODE", "1").arg(cli);
    }
    let child = command.args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()?;
    reap(child);
    Ok(())
}

fn code_candidates(dirs: impl Iterator<Item = PathBuf>) -> impl Iterator<Item = PathBuf> {
    dirs.filter(|dir| dir.is_absolute()).map(|dir| {
        #[cfg(windows)]
        {
            if dir.join("code.cmd").is_file() { return dir.join("../Code.exe"); }
            dir.join("Code.exe")
        }
        #[cfg(not(windows))]
        dir.join("code")
    })
}

fn code_executable() -> Option<PathBuf> {
    code_candidates(std::env::split_paths(&std::env::var_os("PATH")?)).find(|path| path.is_file())
}

fn outside(path: &Path, roots: &[PathBuf]) -> bool {
    !path.ancestors().any(|parent| roots.iter().any(|root| me_project::same_absolute_path(parent, root)))
}

pub(crate) fn code_command(project: &Path) -> io::Result<Command> {
    let roots = [project.canonicalize()?, std::env::current_dir()?.canonicalize()?];
    let path = std::env::var_os("PATH").unwrap_or_default();
    let dirs: Vec<_> = std::env::split_paths(&path).filter(|dir| dir.is_absolute())
        .filter_map(|dir| dir.canonicalize().ok()).filter(|dir| outside(dir, &roots)).collect();
    let exe = code_candidates(dirs.iter().cloned()).filter_map(|path| path.canonicalize().ok())
        .find(|path| path.is_file() && outside(path, &roots))
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "VS Code CLI unavailable. Install VS Code and add its bin directory to PATH."))?;
    let install = exe.parent().ok_or_else(|| io::Error::other("Invalid VS Code installation path"))?;
    let mut command = Command::new(display_path(exe.to_path_buf()));
    remove_copilot_env(&mut command);
    command.current_dir(display_path(install.to_path_buf()));
    let safe_path = std::env::join_paths(dirs.into_iter().map(display_path)).map_err(io::Error::other)?;
    command.env("PATH", safe_path).env_remove("NODE_OPTIONS").env_remove("NODE_PATH")
        .env_remove("VSCODE_CWD").env_remove("VSCODE_IPC_HOOK_CLI").env_remove("VSCODE_DEV");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let cli = windows_cli_script(install)?;
        if !cli.is_file() || !outside(&cli, &roots) || !cli.ancestors().any(|dir| me_project::same_absolute_path(dir, install)) {
            return Err(io::Error::other("VS Code CLI script is outside its installation."));
        }
        command.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW)
            .env("ELECTRON_RUN_AS_NODE", "1").arg(display_path(cli));
    }
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    Ok(command)
}

fn remove_copilot_env(command: &mut Command) {
    command.env_remove("ME_COPILOT_API_KEY").env_remove("ME_COPILOT_MODEL").env_remove("ME_COPILOT_BASE_URL");
}

#[cfg(windows)]
fn wrapped_cli(wrapper: &str) -> Option<PathBuf> {
    wrapper.lines().find_map(|line| {
        let mut args = line.split_ascii_whitespace();
        if args.next()? != r#""%~dp0..\Code.exe""# { return None; }
        let script = args.next()?.strip_prefix(r#""%~dp0..\"#)?.strip_suffix('"')?;
        if args.next()? != "%*" || args.next().is_some() { return None; }
        const ENTRY: &str = r"resources\app\out\cli.js";
        if script == ENTRY { return Some(PathBuf::from(script)); }
        let (version, entry) = script.split_once('\\')?;
        (entry == ENTRY && (7..=40).contains(&version.len()) && version.bytes().all(|digit| digit.is_ascii_hexdigit()))
            .then(|| PathBuf::from(script))
    })
}

#[cfg(windows)]
fn windows_cli_script(install: &Path) -> io::Result<PathBuf> {
    let wrapped = me_project::open_plain_file(&install.join("bin/code.cmd"), false, false).ok().and_then(|file| {
        let mut text = String::new();
        file.take(8193).read_to_string(&mut text).ok()?;
        if text.len() > 8192 { return None; }
        wrapped_cli(&text)
    });
    let relative = wrapped.unwrap_or_else(|| PathBuf::from("resources/app/out/cli.js"));
    install.join(relative).canonicalize().map_err(|_| io::Error::other("VS Code CLI script is unavailable. Repair the VS Code installation."))
}

#[cfg(all(windows, test))]
#[test]
fn vscode_chat_reads_only_the_fixed_official_windows_cli_wrapper() {
    let versioned = r#""%~dp0..\Code.exe" "%~dp0..\5333c1dd67\resources\app\out\cli.js" %*"#;
    assert_eq!(wrapped_cli(versioned), Some(PathBuf::from(r"5333c1dd67\resources\app\out\cli.js")));
    let legacy = r#""%~dp0..\Code.exe" "%~dp0..\resources\app\out\cli.js" %*"#;
    assert_eq!(wrapped_cli(legacy), Some(PathBuf::from(r"resources\app\out\cli.js")));
    assert!(wrapped_cli(&versioned.replace("5333c1dd67", "..")).is_none());
    assert!(wrapped_cli(&format!("{versioned} & extra")).is_none());
}

#[cfg(windows)]
fn open_associated(path: &Path) -> bool {
    // A Windows .js Open verb can execute the source through WSH. Use its Edit verb.
    let mut command = Command::new("notepad.exe");
    remove_copilot_env(&mut command);
    script_assets::open_windows_editor(path) || command.arg(path).spawn().map(reap).is_ok()
}

#[cfg(not(windows))]
fn open_associated(path: &Path) -> bool {
    let opener = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    let mut command = Command::new(opener);
    remove_copilot_env(&mut command);
    command.arg(path).spawn().map(reap).is_ok()
}

#[cfg(test)]
#[path = "creator_navigation_tests.rs"]
mod creator_tests;

#[cfg(test)]
#[path = "navigation/vscode_tests.rs"]
mod vscode_tests;
