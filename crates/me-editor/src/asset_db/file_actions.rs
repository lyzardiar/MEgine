//! Project file actions share the script debugger's text editor and the Console's clipboard.
use crate::{inspector_panel::script_console, state::EditorState};
use me_agent::ContextAttachment;
use std::{path::{Path, PathBuf}, process::Command};

pub(crate) fn is_text(path: &Path) -> bool {
    matches!(path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase().as_str(),
        "js" | "mjs" | "ts" | "rs" | "wgsl" | "json" | "ron" | "md" | "txt")
}

pub(crate) fn text_path(state: &EditorState, path: &Path) -> Option<PathBuf> {
    if !is_text(path) { return None; }
    let project = state.project_root.canonicalize().ok()?;
    let assets = state.assets_root.canonicalize().ok()?;
    let resolved = me_project::contained_file(&project, path.strip_prefix(&state.project_root).ok()?, "AssetMissing").ok()?;
    (assets.starts_with(&project) && resolved.starts_with(assets) && is_text(&resolved)).then_some(resolved)
}

pub(crate) fn edit(state: &mut EditorState, path: &Path, open: impl FnOnce(&Path) -> bool) {
    let rel = state.rel_path(path);
    let Some(file) = text_path(state, path) else {
        state.log("WARN", format!("Missing or invalid text asset: {rel}"));
        return;
    };
    if open(&file) {
        state.log("INFO", format!("Requested text editor for '{rel}'"));
    } else {
        state.log("WARN", format!("Could not launch a text editor for '{rel}'"));
    }
}

pub(crate) fn attach(state: &mut EditorState) {
    if state.agent_busy() {
        state.agent_ui.status = "Finish or stop the current request before changing attachments.".into();
        return;
    }
    if state.agent_ui.code.preview.is_some() {
        state.agent_ui.status = "Apply or discard the preview first.".into();
        return;
    }
    state.agent_ui.code.context = None;
    let Some(file) = state.selected_asset.as_deref().filter(|path| text_path(state, path).is_some()) else {
        state.log("WARN", "Select an existing project text file");
        return;
    };
    let file = file.to_owned();
    let path = state.rel_path(&file);
    crate::code_editor::assistant::attach_file(state, &file);
    if state.agent_ui.code.context.is_some() { state.agent.sessions.active_mut().attach(ContextAttachment::File { path }); }
    state.open_dock_panel("copilot", "AI Chat", &["inspector", "lighting"]);
}

fn file_manager_command(target: &Path) -> Command {
    #[cfg(windows)]
    {
        // The project root can be canonicalized as \\?\C:\... or \\?\UNC\... .
        // Explorer expects ordinary drive / UNC paths as its shell arguments.
        let mut command = Command::new("explorer.exe");
        command.arg("/select,").arg(me_project::cache_paths::to_display_path(target));
        command
    }
    #[cfg(target_os = "macos")]
    {
        let mut command = Command::new("open");
        command.arg("-R").arg(target);
        command
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let mut command = Command::new("xdg-open");
        command.arg(if target.is_dir() { target } else { target.parent().unwrap_or(target) });
        command
    }
}

pub(crate) fn reveal_in_file_manager(target: &Path) -> std::io::Result<()> {
    launch_file_manager(file_manager_command(target))
}

#[cfg(not(test))]
fn launch_file_manager(mut command: Command) -> std::io::Result<()> {
    let mut child = command.spawn()?;
    std::thread::spawn(move || { let _ = child.wait(); });
    Ok(())
}

// Test the final OS arguments through the real menus without opening a desktop window.
#[cfg(test)]
thread_local! {
    pub(crate) static FILE_MANAGER_COMMANDS: std::cell::RefCell<Vec<Command>> = const { std::cell::RefCell::new(Vec::new()) };
}

#[cfg(test)]
fn launch_file_manager(command: Command) -> std::io::Result<()> {
    FILE_MANAGER_COMMANDS.with_borrow_mut(|requests| requests.push(command));
    Ok(())
}

impl EditorState {
    pub fn copy_selected_asset_path(&mut self) {
        self.copy_path_with(script_console::copy_clipboard);
    }

    fn copy_path_with(&mut self, write: impl FnOnce(&str) -> bool) {
        let target = self.selected_asset.as_deref().unwrap_or(&self.current_dir);
        let rel = self.asset_rel(target);
        if write(&rel) {
            self.log("INFO", format!("Copied asset path: {rel}"));
            self.clipboard_text = rel;
        } else {
            self.log("WARN", "Could not copy asset path to the system clipboard");
        }
    }

    pub fn show_in_explorer(&mut self) {
        let target = self.selected_asset.as_deref().unwrap_or(&self.current_dir);
        let rel = self.rel_path(target);
        if !target.exists() {
            self.log("WARN", format!("Missing asset: {rel}"));
            return;
        }
        match reveal_in_file_manager(target) {
            Ok(()) => self.log("INFO", format!("Requested file manager for '{rel}'")),
            Err(error) => self.log("WARN", format!("Could not open file manager: {error}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_file_actions_are_independent_and_handle_unicode() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-audit/project-actions");
        std::fs::create_dir_all(&dir).unwrap();
        let stage = me_project::StagingDir::new(&dir.canonicalize().unwrap()).unwrap();
        let assets = stage.path().join("assets");
        std::fs::create_dir(&assets).unwrap();
        let path = assets.join("角色 & UI.js");
        std::fs::write(&path, "// text").unwrap();
        let mut state = EditorState::for_project(stage.path().to_owned(), assets.clone());
        state.selected_asset = Some(path.clone());
        let before = state.agent.sessions.active().attachments.len();
        let mut opened = false;
        edit(&mut state, &path, |actual| {
            assert_eq!(actual, path.canonicalize().unwrap());
            opened = true;
            true
        });
        assert!(opened);
        assert_eq!(state.agent.sessions.active().attachments.len(), before);
        edit(&mut state, &assets.join("missing.js"), |_| panic!("missing file dispatched"));
        // Joining onto a Windows verbatim path normalizes ".." before the editor sees it.
        let mut raw = assets.as_os_str().to_owned();
        raw.push(std::path::MAIN_SEPARATOR_STR);
        raw.push(Path::new("..").join("assets").join("角色 & UI.js"));
        let traversal = Path::new(&raw);
        assert!(traversal.components().any(|part| part == std::path::Component::ParentDir));
        edit(&mut state, traversal, |_| panic!("unexpected path"));
        attach(&mut state);
        assert_eq!(state.agent.sessions.active().attachments.len(), before + 1);
        state.copy_path_with(|text| text == "assets/角色 & UI.js");
        assert_eq!(state.clipboard_text, "assets/角色 & UI.js");
        state.selected_asset = None;
        state.copy_path_with(|_| false);
        assert_eq!(state.clipboard_text, "assets/角色 & UI.js");
    }
}
