use super::*;
use std::{fs, path::Path};

fn editor(source: &str) -> (me_project::StagingDir, EditorState, PathBuf) {
    let parent = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/hub_32826711/editor-code/assistant-tests");
    fs::create_dir_all(&parent).unwrap();
    let stage = me_project::StagingDir::new(&parent.canonicalize().unwrap()).unwrap();
    let assets = stage.path().join("assets");
    fs::create_dir(&assets).unwrap();
    let mut state = EditorState::for_project(stage.path().to_owned(), assets.clone());
    let path = assets.join("script.js");
    fs::write(&path, source).unwrap();
    crate::code_editor::open(&mut state, &path);
    (stage, state, path)
}

fn select(state: &mut EditorState, source: &str) {
    let buffer = &mut state.code.current().unwrap().buffer;
    let start = buffer.text.find(source).unwrap();
    buffer.set(start, false);
    buffer.set(start + source.len(), true);
}

fn propose(state: &mut EditorState, text: &str) -> String {
    state.agent.sessions.active_mut().mode = AgentMode::Edit;
    finish(state, "Proposed change.".into(), Some(text.into()));
    state.agent_ui.code.preview.as_ref().unwrap().id.clone()
}

fn turn(state: &mut EditorState, role: TurnRole, text: &str) {
    state.agent.sessions.active_mut().push_turn(role, text, Vec::new(), None);
}

#[test]
fn shares_only_the_explicit_unsaved_selection_and_project_relative_label() {
    let (_stage, mut state, path) = editor("// before-private\r\nconst name = 'old';\r\n// after-private\r\n");
    let hidden = state.assets_root.join("other.js");
    fs::write(&hidden, "unattached script").unwrap();
    state.agent.sessions.active_mut().attach(me_agent::ContextAttachment::File { path: hidden.display().to_string() });
    select(&mut state, "old");
    state.code.current().unwrap().buffer.insert("世界");
    let selected = "const name = '世界';";
    select(&mut state, selected);
    attach(&mut state);

    let attached = state.agent_ui.code.context.as_ref().unwrap();
    assert_eq!(attached.source, selected);
    assert_eq!(attached.label, "L2–2 · script.js");
    assert_eq!(attached.relative, "assets/script.js");
    assert_eq!(attached.index(&state), Ok(0));

    select(&mut state, "after-private");
    let request = messages(&state, "Explain this.");
    assert_eq!(request.len(), 2);
    assert_eq!(request[1], ("user".into(), format!("Explain this.\n\nAttached source (assets/script.js, L2–2 · script.js)\n{selected}")));
    assert!(!request.iter().any(|(_, text)| text.contains("private") || text.contains("other.js")));
    assert!(fs::read_to_string(path).unwrap().contains("'old'"));
    assert!(action(&mut state, "AgentCodeDetach"));
    assert_eq!(messages(&state, "Explain this.")[1], ("user".into(), "Explain this.".into()));
}

#[test]
fn requires_a_smaller_selection_when_the_whole_buffer_exceeds_the_context_limit() {
    let source = "x".repeat(CONTEXT_LIMIT + 1);
    let (_stage, mut state, _) = editor(&source);
    attach(&mut state);
    assert!(state.agent_ui.code.context.is_none());
    assert!(state.agent_ui.status.contains("64 KiB"));
    select(&mut state, "xxx");
    attach(&mut state);
    assert_eq!(state.agent_ui.code.context.as_ref().unwrap().source, "xxx");
}

#[test]
fn sends_recent_turns_after_opt_in_and_respects_the_history_size_limit() {
    let mut state = EditorState::default();
    turn(&mut state, TurnRole::User, "old local conversation");
    state.agent_ui.code.history_start = state.agent.sessions.active().turns.len();
    turn(&mut state, TurnRole::System, "local status");
    for i in 0..11 { turn(&mut state, if i % 2 == 0 { TurnRole::Assistant } else { TurnRole::User }, &format!("remote {i}")); }

    let request = messages(&state, "new question");
    let expected: Vec<(String, String)> = (1..11).map(|i| ((if i % 2 == 0 { "assistant" } else { "user" }).to_owned(), format!("remote {i}"))).collect();
    assert_eq!(&request[1..11], expected.as_slice());
    assert_eq!(request[11], ("user".into(), "new question".into()));
    assert_eq!(request.len(), 12);

    turn(&mut state, TurnRole::Assistant, &"x".repeat(32 * 1024));
    turn(&mut state, TurnRole::User, "latest remote turn");
    turn(&mut state, TurnRole::System, "model error details");
    let request = messages(&state, "next question");
    assert_eq!(&request[1..], &[("user".into(), "latest remote turn".into()), ("user".into(), "next question".into())]);
}

#[test]
fn accepts_one_complete_fence_and_preserves_crlf_and_final_newline() {
    let source = "keep\r\nold\r\n";
    let (_stage, mut state, _) = editor(source);
    attach(&mut state);
    let target = state.agent_ui.code.context.as_ref().unwrap();
    assert!(target.label.starts_with("file · "));
    let reply = "Change one line.\n```js\nkeep\nnew\n```\nExplanation.";
    let replaced = replacement(reply, source).unwrap();
    assert_eq!(replaced, "keep\r\nnew\r\n");
    assert_eq!(replacement(reply, "keep\r\nold").unwrap(), "keep\r\nnew");
    let proposal = preview(target, replaced).unwrap();
    assert_eq!(proposal.diff, "- old\n+ new\n");
    assert!(preview(target, source.to_owned()).is_none());
    assert!(preview(target, "bad\0data".to_owned()).is_none());
    assert!(preview(target, "x".repeat(CONTEXT_LIMIT + 1)).is_none());

    for ambiguous in ["plain explanation", "```js\nmissing close", "```js\n```", "```diff\n-old\n+new\n```", "```patch\nnew\n```", "```js extra\nnew\n```", "```js\nnew\n```\n```js\nmore\n```"] {
        assert!(replacement(ambiguous, source).is_none(), "accepted {ambiguous}");
    }
}

#[test]
fn approval_edits_only_the_selected_buffer_range_and_can_be_undone() {
    let source = "// keep\r\nconst n = 1;\r\n// keep too\r\n";
    let (_stage, mut state, path) = editor(source);
    select(&mut state, "const n = 1;");
    attach(&mut state);
    let id = propose(&mut state, "const n = 2;");
    assert_eq!(state.code.docs[0].buffer.text, source);
    assert!(action(&mut state, "AgentCodeApply_wrong"));
    assert!(state.agent_ui.code.preview.is_some());

    let apply_name = format!("AgentCodeApply_{id}");
    state.agent.sessions.active_mut().mode = AgentMode::Ask;
    assert!(action(&mut state, &apply_name));
    assert_eq!(state.code.docs[0].buffer.text, source);
    state.agent.sessions.active_mut().mode = AgentMode::Edit;
    assert!(action(&mut state, &apply_name));
    assert!(state.agent_ui.code.preview.is_none());
    assert!(state.agent_ui.code.context.is_none());
    let doc = &mut state.code.docs[0];
    assert_eq!(doc.buffer.text, "// keep\r\nconst n = 2;\r\n// keep too\r\n");
    assert!(doc.dirty());
    assert_eq!(fs::read_to_string(&path).unwrap(), source);
    doc.buffer.undo();
    assert_eq!(doc.buffer.text, source);
    assert!(!doc.dirty());
}

#[test]
fn stale_review_refuses_to_override_buffer_changes_and_can_be_discarded() {
    let source = "const n = 1;\n";
    let (_stage, mut state, path) = editor(source);
    attach(&mut state);
    let id = propose(&mut state, "const n = 2;\n");
    let buffer = &mut state.code.current().unwrap().buffer;
    buffer.set(0, false);
    buffer.insert("// manual edit\n");

    assert!(action(&mut state, &format!("AgentCodeApply_{id}")));
    assert!(state.agent_ui.status.contains("Code changed"));
    assert!(state.agent_ui.code.preview.is_some());
    assert!(action(&mut state, "AgentDiscardCode"));
    assert!(state.agent_ui.code.preview.is_none());
    assert_eq!(submit(&mut state, "/review").unwrap().unwrap_err(), "Code changed. Attach it again.");
    assert_eq!(state.code.docs[0].buffer.text, "// manual edit\nconst n = 1;\n");
    assert_eq!(fs::read_to_string(path).unwrap(), source);
}

#[test]
fn opening_another_session_resets_source_preview_and_history_boundary() {
    let source = "const n = 1;\n";
    let (_stage, mut state, _) = editor(source);
    let first = state.agent.sessions.active_id.clone();
    turn(&mut state, TurnRole::User, "existing chat turn");
    state.agent_ui.code.history_start = state.agent.sessions.active().turns.len();
    state.agent_ui.code.setup = true;
    attach(&mut state);
    let stale_id = propose(&mut state, "const n = 2;\n");

    state.open_agent_session(None);
    assert_ne!(state.agent.sessions.active_id, first);
    assert!(state.agent.sessions.active().turns.is_empty());
    assert!(state.agent_ui.code.context.is_none());
    assert!(state.agent_ui.code.preview.is_none());
    assert!(!state.agent_ui.code.setup);
    assert_eq!(state.agent_ui.code.history_start, 0);
    assert!(submit(&mut state, "/perf").is_none());

    state.open_agent_session(Some(&first));
    assert_eq!(state.agent.sessions.active().turns[0].content, "existing chat turn");
    assert!(state.agent_ui.code.context.is_none());
    assert!(state.agent_ui.code.preview.is_none());
    assert!(action(&mut state, &format!("AgentCodeApply_{stale_id}")));
    assert_eq!(state.code.docs[0].buffer.text, source);
}
