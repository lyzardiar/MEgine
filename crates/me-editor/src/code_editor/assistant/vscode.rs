//! Open the official VS Code Chat client with explicitly attached, saved files.
use super::Snapshot;
use crate::{script_debug_ui::{code_chat_command, display_path, reap}, state::EditorState};
use me_agent::AgentMode;
use std::{path::PathBuf, process::Command};

fn chat_mode(mode: AgentMode) -> Result<&'static str, &'static str> {
    match mode {
        AgentMode::Ask => Ok("ask"),
        AgentMode::Edit => Ok("edit"),
        AgentMode::Agent => Ok("agent"),
        AgentMode::Plan => Err("VS Code Chat has no built-in Plan mode in its CLI. Choose Ask, Edit, or Agent."),
    }
}

fn attachment_path(state: &EditorState, snapshot: &Snapshot) -> Result<PathBuf, String> {
    if !snapshot.path.is_absolute() { return Err("Attach an absolute path from the current project.".into()); }
    if let Some(doc) = snapshot.closed_file(state)? { return Ok(display_path(doc.path)); }
    let doc = &state.code.docs[snapshot.index(state)?];
    if snapshot.range != (0..doc.buffer.text.len()) {
        return Err("VS Code Chat needs complete files. Clear the selection and attach the saved file again.".into());
    }
    doc.verify_saved(&state.project_root, &state.assets_root, snapshot.saved_stamp)?;
    Ok(display_path(doc.path.clone()))
}

fn add_chat_args(command: &mut Command, mode: &str, files: &[PathBuf]) {
    command.args(["chat", "--mode", mode, "--new-window"]);
    for file in files { command.arg("--add-file").arg(file); }
}

pub(super) fn open(state: &mut EditorState) {
    let start = || -> Result<(), String> {
        if !state.agent.ui.code.objects.is_empty() { return Err("VS Code Chat accepts saved files only. Remove attached GameObjects first.".into()); }
        let mode = chat_mode(state.agent.orchestrator.sessions.active().mode)?;
        let mut command = code_chat_command(&state.project_root).map_err(|error| error.to_string())?;
        let files = state.agent.ui.code.context.iter().map(|snapshot| attachment_path(state, snapshot)).collect::<Result<Vec<_>, _>>()?;
        add_chat_args(&mut command, mode, &files);
        reap(command.spawn().map_err(|error| format!("Could not start VS Code Chat: {error}"))?);
        Ok(())
    };
    state.agent.ui.status = match start() {
        Ok(()) => "Requested a new VS Code Chat window. Your draft is still here.".into(),
        Err(error) => error,
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, path::Path};

    fn fixture(source: &str) -> (me_project::StagingDir, EditorState, PathBuf) {
        let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/hub_32826711/production/case/vscode-chat");
        fs::create_dir_all(&artifacts).unwrap();
        let stage = me_project::StagingDir::new(&artifacts.canonicalize().unwrap()).unwrap();
        let assets = stage.path().join("assets");
        fs::create_dir(&assets).unwrap();
        let path = assets.join("文档 (draft)&test.js");
        fs::write(&path, source).unwrap();
        let mut state = EditorState::for_project(stage.path().to_owned(), assets);
        crate::code_editor::open(&mut state, &path);
        (stage, state, path)
    }

    fn attached(state: &EditorState) -> Result<PathBuf, String> {
        attachment_path(state, state.agent.ui.code.context.first().unwrap())
    }

    #[test]
    fn vscode_chat_only_passes_mode_and_explicit_file_paths_as_arguments() {
        let (_stage, mut state, path) = fixture("const ready = true;");
        state.agent.draft = "private draft --add-file outside".into();
        let mut empty = Command::new("test-code");
        add_chat_args(&mut empty, chat_mode(AgentMode::Ask).unwrap(), &[]);
        assert_eq!(empty.get_args().collect::<Vec<_>>(), ["chat", "--mode", "ask", "--new-window"].map(std::ffi::OsStr::new));
        super::super::attach(&mut state);
        let file = attached(&state).unwrap();
        assert_eq!(file, display_path(path));
        let mut command = Command::new("test-code");
        add_chat_args(&mut command, chat_mode(AgentMode::Edit).unwrap(), std::slice::from_ref(&file));
        let args: Vec<_> = command.get_args().collect();
        assert_eq!(args[..5], ["chat", "--mode", "edit", "--new-window", "--add-file"].map(std::ffi::OsStr::new));
        assert_eq!(args[5..], [file.as_os_str()]);
        assert_eq!(state.agent.draft, "private draft --add-file outside");
        assert_eq!(chat_mode(AgentMode::Agent), Ok("agent"));
        assert!(chat_mode(AgentMode::Plan).is_err());
    }

    #[test]
    fn vscode_chat_rejects_partial_stale_and_unsaved_attachments() {
        let (_stage, mut state, _) = fixture("const ready = true;");
        let buffer = &mut state.code.docs[0].buffer;
        buffer.set(0, false);
        buffer.set(5, true);
        super::super::attach(&mut state);
        assert!(attached(&state).unwrap_err().contains("complete files"));
        state.code.docs[0].buffer.insert("let");
        assert!(attached(&state).unwrap_err().contains("Attach it again"));
        super::super::attach(&mut state);
        assert!(attached(&state).unwrap_err().contains("Save this attachment"));
    }

    #[test]
    fn vscode_chat_rechecks_saved_bytes_and_same_path_replacement() {
        let (_stage, mut state, path) = fixture("\u{feff}const ready = true;\r\n");
        super::super::attach(&mut state);
        assert!(attached(&state).is_ok());
        fs::write(&path, "const hidden = true;").unwrap();
        assert!(attached(&state).unwrap_err().contains("changed on disk"));

        let (_stage, mut state, path) = fixture("const ready = true;");
        super::super::attach(&mut state);
        fs::rename(&path, path.with_file_name("prior.js")).unwrap();
        fs::write(&path, "const ready = true;").unwrap();
        assert!(attached(&state).unwrap_err().contains("changed on disk"));
        state.code.docs[0] = super::super::Document::load(&state, &path).unwrap();
        assert!(attached(&state).unwrap_err().contains("changed since attachment"));
        super::super::attach(&mut state);
        assert!(attached(&state).is_ok());
    }
}
