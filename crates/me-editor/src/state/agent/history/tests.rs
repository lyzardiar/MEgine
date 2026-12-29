use super::*;
use crate::state::EditorState;
use me_agent::TurnRole;

fn project() -> me_project::StagingDir {
    let scratch = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-wave2/chat-tests");
    fs::create_dir_all(&scratch).unwrap();
    let project = me_project::StagingDir::new(&scratch).unwrap();
    fs::create_dir(project.path().join("assets")).unwrap();
    project
}

fn window(root: &Path) -> EditorState {
    let mut state = EditorState::for_project(root.into(), root.join("assets"));
    state.bind_native_chat_history();
    state
}

#[test]
fn native_chat_opt_in_restore_interrupted_request_clear_and_disable() {
    let project = project();
    let root = project.path();
    let file = root.join(DIRECTORY).join(FILE);
    let mut first = window(root);
    assert!(!first.saves_chat_history());
    first.open_agent_session(None);
    assert!(!file.exists());

    first.toggle_chat_drawer();
    first.toggle_chat_history();
    assert!(first.saves_chat_history());
    first.toggle_chat_drawer();
    first.agent.orchestrator.sessions.active_mut().mode = AgentMode::Edit;
    first.agent.orchestrator.sessions.active_mut().attach(ContextAttachment::File { path: "private-folder/附件.rs".into() });
    first.agent.draft = "private-unsent-draft".into();
    assert!(first.submit_agent_prompt("/spawn cube".into(), &mut me_app::App::new(), None));
    assert!(first.agent.ui.approval.is_some());
    let data = fs::read_to_string(&file).unwrap();
    assert!(!data.contains("private-folder") && !data.contains("private-unsent-draft"));
    let id = first.agent.orchestrator.sessions.active_id.clone();
    drop(first);

    let mut reopened = window(root);
    assert!(reopened.saves_chat_history());
    assert_eq!(reopened.agent.orchestrator.sessions.active_id, id);
    assert_eq!(reopened.agent.orchestrator.sessions.sessions.len(), 2);
    assert!(!reopened.agent_busy() && reopened.agent.ui.approval.is_none());
    let session = reopened.agent.orchestrator.sessions.active();
    assert!(session.attachments.is_empty() && reopened.agent.draft.is_empty());
    assert_eq!(session.turns[0].content, "/spawn cube");
    assert_eq!(session.turns[0].attachments[0].chip_label(), "附件.rs");
    assert!(session.turns.iter().all(|t| t.checkpoint_tx_depth.is_none()));
    assert_eq!(session.turns.last().unwrap().role, TurnRole::System);
    reopened.toggle_chat_drawer();
    reopened.clear_chat_history();
    assert_eq!(reopened.agent.orchestrator.sessions.sessions.len(), 2);
    reopened.agent.ui.pending_erase = Some(crate::state::ChatErase::Conversations);
    reopened.confirm_stop_chat_saving();
    assert!(reopened.saves_chat_history());
    reopened.clear_chat_history();
    assert!(reopened.agent.orchestrator.sessions.active().turns.is_empty());
    let mut resumed = window(root);
    assert!(resumed.saves_chat_history() && resumed.agent.orchestrator.sessions.active().turns.is_empty());
    resumed.agent.orchestrator.sessions.active_mut().push_turn(TurnRole::User, "retained in memory", vec![], None);
    resumed.persist_chat_history();
    resumed.toggle_chat_drawer();
    let saved = fs::read(&file).unwrap();
    resumed.toggle_chat_history();
    assert!(resumed.saves_chat_history());
    resumed.clear_chat_history();
    assert_eq!(fs::read(&file).unwrap(), saved);
    resumed.toggle_chat_drawer();
    resumed.toggle_chat_drawer();
    resumed.confirm_stop_chat_saving();
    assert_eq!(fs::read(&file).unwrap(), saved, "no stale confirmation after closing the drawer");
    resumed.toggle_chat_history();
    resumed.confirm_stop_chat_saving();
    assert!(!resumed.saves_chat_history());
    assert_eq!(resumed.agent.orchestrator.sessions.active().turns.len(), 1);
    let after = window(root);
    assert!(!after.saves_chat_history() && after.agent.orchestrator.sessions.active().turns.is_empty());
    assert!(!fs::read_to_string(file).unwrap().contains("retained in memory"));
}

#[test]
fn native_chat_rejects_stale_foreign_oversized_and_corrupt_history() {
    let first = project();
    let second = project();
    let root = first.path();
    let path = root.join(DIRECTORY).join(FILE);
    let mut store = empty_sessions();
    store.active_mut().push_turn(TurnRole::User, "visible", vec![], None);
    let (mut winner, _) = Binding::open(root).unwrap();
    let (mut stale, _) = Binding::open(root).unwrap();
    assert!(winner.save(second.path(), Some(&store), false).is_err());
    assert!(!second.path().join(DIRECTORY).exists());
    winner.save(root, Some(&store), false).unwrap();
    let original = fs::read(&path).unwrap();
    assert!(stale.save(root, None, false).is_err());
    assert_eq!(fs::read(&path).unwrap(), original);

    let other_dir = second.path().join(DIRECTORY);
    fs::create_dir_all(&other_dir).unwrap();
    fs::copy(&path, other_dir.join(FILE)).unwrap();
    assert!(Binding::open(second.path()).is_err());

    let mut invalid_seq: serde_json::Value = serde_json::from_slice(&original).unwrap();
    invalid_seq["sessions"]["next_seq"] = serde_json::json!(1);
    for broken in [vec![b'{'], serde_json::to_vec(&invalid_seq).unwrap(), vec![b' '; MAX_BYTES + 1]] {
        fs::write(&path, &broken).unwrap();
        assert!(Binding::open(root).is_err());
        assert!(winner.save(root, None, false).is_err());
        assert_eq!(fs::read(&path).unwrap(), broken);
    }
}

#[test]
fn native_chat_busy_writer_preserves_previous_archive_and_retries() {
    let project = project();
    let root = project.path();
    let (mut binding, _) = Binding::open(root).unwrap();
    let store = empty_sessions();
    binding.save(root, Some(&store), false).unwrap();
    let dir = root.join(DIRECTORY);
    let bytes = fs::read(dir.join(FILE)).unwrap();
    let lock = open_plain_file(&dir.join("writer.lock"), true, false).unwrap();
    lock.try_lock().unwrap();
    assert!(binding.save(root, None, false).is_err());
    assert_eq!(fs::read(dir.join(FILE)).unwrap(), bytes);
    drop(lock);
    binding.save(root, None, false).unwrap();
    assert!(!Binding::open(root).unwrap().0.enabled);
}
