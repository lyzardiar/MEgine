use super::*;
use me_app::App;

fn object(app: &mut App, name: &str) -> me_ecs::Entity {
    app.world.spawn((me_scene::SceneName(name.to_owned()), me_ecs::LocalTransform::IDENTITY)).id()
}

fn click(state: &mut EditorState, app: &mut App, name: &str) {
    crate::control_actions::route_dynamic_click(name, false, state, app, None);
}

#[test]
fn pickers_share_only_the_chosen_script_and_object_and_preserve_the_current_buffer() {
    let (_stage, mut state, first) = editor("before-private\nvisible\nafter-private");
    let mut app = App::new();
    let actor = object(&mut app, "玩家");
    object(&mut app, "private-object");
    let script = state.assets_root.join("motor.ts");
    fs::write(&script, "export const speed = 3").unwrap();
    fs::write(state.assets_root.join("secret.js"), "private-source").unwrap();
    state.refresh_assets();
    select(&mut state, "visible");
    click(&mut state, &mut app, "AgentAttachCurrent");
    for (menu, text) in [("AgentPickScripts", "motor.ts"), ("AgentPickObjects", "玩家")] {
        click(&mut state, &mut app, menu);
        let index = state.agent.ui.code.picker.iter().position(|s| s.contains(text)).unwrap();
        click(&mut state, &mut app, &format!("AgentPickEntry_{index}"));
        assert!(state.agent.ui.status.is_empty(), "{}", state.agent.ui.status);
    }
    let code = &state.agent.ui.code;
    assert_eq!(code.context.len(), 2);
    assert_eq!(code.objects.len(), 1);
    assert_eq!(code.objects[0].entity, actor);
    assert_eq!(state.code.docs[state.code.active].path, first);
    assert_eq!(state.code.docs.len(), 1);
    for target in &code.context { target.verify(&state).unwrap(); }
    code.objects[0].validate(&state, &app).unwrap();
    let request = messages(&state, "Explain");
    let content = &request.last().unwrap().1;
    assert!(content.contains("玩家") && content.contains("speed = 3") && content.contains("visible"));
    assert!(!content.contains("private") && !content.contains("secret.js"));
    assert!(!content.contains(&state.project_root.to_string_lossy().to_string()));
    click(&mut state, &mut app, "AgentObjectDetach_0");
    assert!(state.agent.ui.code.objects.is_empty());
    assert_eq!(state.agent.ui.code.context.len(), 2);
    state.selected_asset = Some(first);
    click(&mut state, &mut app, "AgentAttachAsset");
    assert_eq!(state.agent.ui.code.context.len(), 2);
    assert_eq!(state.agent.ui.code.context[0].source, "before-private\nvisible\nafter-private");
}

#[test]
fn a_changed_scene_or_file_blocks_send_without_losing_the_draft() {
    let (_stage, mut state, first) = editor("original");
    let mut app = App::new();
    let entity = object(&mut app, "Pawn");
    state.selected = Some(entity);
    state.agent.draft = "/review".into();
    click(&mut state, &mut app, "AgentAttachSelection");
    click(&mut state, &mut app, "AgentAttachSelection");
    assert_eq!(state.agent.ui.code.objects.len(), 1);
    state.active_scene_path = Some(state.assets_root.join("next.mscene.ron"));
    state.send_agent_draft(&mut app, None);
    assert!(state.agent.ui.status.contains("scene changed"));
    state.active_scene_path = None;
    app.world.despawn(entity);
    state.send_agent_draft(&mut app, None);
    assert!(state.agent.ui.status.contains("no longer exists"));
    click(&mut state, &mut app, "AgentObjectDetach_0");
    select(&mut state, "original");
    state.code.current().unwrap().buffer.insert("草稿");
    attach(&mut state);
    state.agent.ui.code.context[0].verify(&state).unwrap();
    fs::write(&first, "disk conflict").unwrap();
    state.send_agent_draft(&mut app, None);
    assert!(state.agent.ui.status.contains("changed on disk"));
    assert_eq!(state.agent.draft, "/review");
    assert!(state.agent.orchestrator.sessions.active().turns.is_empty() && !state.agent_busy());
}

#[test]
fn object_attachments_never_become_scene_commands_or_inline_completions() {
    let (_stage, mut state, _) = editor("const n = 5;");
    let mut app = App::new();
    state.selected = Some(object(&mut app, "Player"));
    click(&mut state, &mut app, "AgentAttachSelection");
    assert!(!state.submit_agent_prompt("/spawn cube".into(), &mut app, None));
    assert!(state.agent.ui.status.contains("require model chat"));
    state.agent.ui.code.model = Some(Config::new("http://127.0.0.1:1/v1", "test").unwrap());
    state.agent.orchestrator.sessions.active_mut().mode = AgentMode::Agent;
    for text in ["/complete", "/scene add cube"] {
        assert!(!state.submit_agent_prompt(text.into(), &mut app, None));
        assert!(!state.agent_busy());
    }
    turn(&mut state, TurnRole::User, "old chat");
    click(&mut state, &mut app, "AgentUseLocal");
    assert_eq!(messages(&state, "A").len(), 2);
    assert_eq!(state.agent.ui.code.objects.len(), 1);
    state.open_agent_session(None);
    assert!(state.agent.ui.code.objects.is_empty());
}

#[test]
fn stale_picker_cannot_attach_a_replacement_object_or_exceed_the_combined_limit() {
    let (_stage, mut state, _) = editor(&"a".repeat(CONTEXT_LIMIT));
    let mut app = App::new();
    let entity = object(&mut app, "Before");
    click(&mut state, &mut app, "AgentPickObjects");
    app.world.get_mut::<me_scene::SceneName>(entity).unwrap().0 = "After".into();
    click(&mut state, &mut app, "AgentPickEntry_0");
    assert!(state.agent.ui.status.contains("list changed"));
    assert!(state.agent.ui.code.objects.is_empty());
    attach(&mut state);
    state.selected = Some(entity);
    click(&mut state, &mut app, "AgentAttachSelection");
    assert!(state.agent.ui.status.contains("64 KiB"));
    assert!(state.agent.ui.code.objects.is_empty());
    assert_eq!(state.agent.ui.code.context.len(), 1);
}

#[test]
fn mixed_replies_recheck_the_original_object_before_queue_and_apply() {
    for changed_at in ["queue", "apply", "never"] {
        let (_stage, mut state, _) = editor("one");
        let mut app = App::new();
        let actor = object(&mut app, "Pawn");
        attach(&mut state);
        attach_objects(&mut state, &app, &[actor]);
        state.agent.orchestrator.sessions.active_mut().mode = AgentMode::Edit;
        if changed_at == "queue" { app.world.despawn(actor); }
        finish(&mut state, "Review.".into(), vec![(0, "ONE".into())], Some(&app));
        if changed_at == "queue" {
            assert!(state.agent.ui.code.changes.is_empty());
            assert_eq!(state.agent.ui.code.context.len(), 1);
            continue;
        }
        let id = state.agent.ui.code.changes[0].id.clone();
        state.agent.ui.code.objects.clear();
        decide(&mut state, &id, true);
        assert_eq!(state.code.docs[0].buffer.text, "one");
        if changed_at == "apply" { app.world.despawn(actor); }
        state.step_agent_if_running(&mut app, None);
        assert!(!state.agent_busy());
        assert_eq!(state.agent.ui.code.changes.is_empty(), changed_at == "never");
        assert_eq!(state.code.docs[0].buffer.text, if changed_at == "never" { "ONE" } else { "one" });
    }
}

#[test]
fn project_file_stays_closed_until_an_edit_is_accepted() {
    let (_stage, mut state, first) = editor("first");
    let path = state.assets_root.join("second.js");
    let source = "const n = 2;  \n";
    fs::write(&path, source).unwrap();
    attach_file(&mut state, &path);
    assert_eq!(state.code.docs.len(), 1);
    assert_eq!(state.code.docs[state.code.active].path, first);
    assert!(submit(&mut state, "explain this").unwrap().unwrap_err().contains("Choose a model"));
    submit(&mut state, "/review").unwrap().unwrap();
    state.agent.orchestrator.sessions.active_mut().mode = AgentMode::Edit;
    submit(&mut state, "/fix").unwrap().unwrap();
    let id = state.agent.ui.code.changes[0].id.clone();
    assert_eq!(state.code.docs.len(), 1);
    assert!(action(&mut state, &format!("AgentCodeApply_{id}")));
    assert_eq!(state.code.docs.len(), 2);
    let doc = &state.code.docs[state.code.active];
    assert_eq!(doc.path, path);
    assert!(doc.dirty());
    assert_eq!(doc.buffer.text, "const n = 2;\n");
    assert_eq!(fs::read_to_string(path).unwrap(), source);
}

#[test]
fn saved_whole_script_attachments_survive_closing_the_tab() {
    for explorer in [false, true] {
        let (_stage, mut state, path) = editor("const speed = 3;\n");
        let mut app = App::new();
        select(&mut state, "3");
        state.code.current().unwrap().buffer.insert("5");
        crate::code_editor::save(&mut state);
        assert!(!state.code.current().unwrap().dirty());
        select(&mut state, "speed");
        if explorer {
            assert!(crate::code_editor::explorer::press(&mut state, &mut app, "CodeExplorerAttachOpen_assets/script.js"));
        } else {
            state.selected_asset = Some(path.clone());
            click(&mut state, &mut app, "AgentAttachAsset");
        }
        assert!(state.agent.ui.status.is_empty(), "{}", state.agent.ui.status);
        assert_eq!(state.agent.ui.code.context.len(), 1);
        assert_eq!(state.agent.ui.code.context[0].source, "const speed = 5;\n");

        crate::code_editor::request_close(&mut state, false);
        assert!(state.code.docs.is_empty());
        submit(&mut state, "/explain").unwrap().unwrap();
        assert!(state.code.docs.is_empty());
        assert!(suggest::messages(&state, "/complete").unwrap_err().contains("Code changed"));

        fs::write(&path, "const speed = 6;\n").unwrap();
        assert!(submit(&mut state, "/explain").unwrap().unwrap_err().contains("changed on disk"));
        assert!(state.code.docs.is_empty());
    }
}

#[test]
fn current_code_and_unsaved_script_attachments_require_the_original_tab() {
    for (whole_file, selected) in [(false, false), (false, true), (true, false)] {
        let (_stage, mut state, path) = editor("const speed = 3;\n");
        if selected { select(&mut state, "speed"); }
        if whole_file {
            state.code.current().unwrap().buffer.insert("// draft\n");
            state.selected_asset = Some(path);
            click(&mut state, &mut App::new(), "AgentAttachAsset");
        } else {
            attach(&mut state);
        }
        assert!(state.agent.ui.status.is_empty(), "{}", state.agent.ui.status);
        assert_eq!(state.agent.ui.code.context.len(), 1);
        state.agent.ui.code.context[0].verify(&state).unwrap();

        crate::code_editor::request_close(&mut state, false);
        if whole_file { crate::code_editor::discard(&mut state); }
        assert!(state.code.docs.is_empty());
        assert!(submit(&mut state, "/explain").unwrap().unwrap_err().contains("Code changed"));
    }
}

#[test]
fn saved_project_text_can_reopen_and_accept_changes_after_closing() {
    let (_stage, mut state, _) = editor("first");
    let path = state.assets_root.join("notes.txt");
    fs::write(&path, "notes  \n").unwrap();
    crate::code_editor::open(&mut state, &path);
    select(&mut state, "notes");
    state.code.current().unwrap().buffer.insert("edited");
    crate::code_editor::save(&mut state);
    attach_file(&mut state, &path);
    crate::code_editor::request_close(&mut state, false);
    assert_eq!(state.code.docs.len(), 1);
    state.agent.orchestrator.sessions.active_mut().mode = AgentMode::Edit;
    submit(&mut state, "/fix").unwrap().unwrap();
    let id = state.agent.ui.code.changes[0].id.clone();
    assert!(action(&mut state, &format!("AgentCodeApply_{id}")));
    assert!(state.agent.ui.code.changes.is_empty());
    let doc = state.code.current().unwrap();
    assert_eq!(doc.path, path);
    assert_eq!(doc.buffer.text, "edited\n");
    assert!(doc.dirty());
    assert_eq!(fs::read_to_string(path).unwrap(), "edited  \n");
}

#[test]
fn changed_project_attachment_blocks_send_and_keeps_the_original_tab() {
    let (_stage, mut state, first) = editor("first");
    let path = state.assets_root.join("second.js");
    fs::write(&path, "original").unwrap();
    attach_file(&mut state, &path);
    fs::write(&path, "modified").unwrap();
    state.agent.draft = "/review".into();
    state.send_agent_draft(&mut App::new(), None);
    assert!(state.agent.ui.status.contains("changed on disk"));
    assert_eq!(state.agent.draft, "/review");
    assert_eq!(state.code.docs.len(), 1);
    assert_eq!(state.code.docs[state.code.active].path, first);
    assert!(state.agent.orchestrator.sessions.active().turns.is_empty());
}
