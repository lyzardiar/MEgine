use super::*;
use crate::controls_ctx::find_named_rect as rect;

fn editor() -> (me_project::StagingDir, EditorState) {
    let scratch = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-wave2/chat-tests");
    std::fs::create_dir_all(&scratch).unwrap();
    let project = me_project::StagingDir::new(&scratch.canonicalize().unwrap()).unwrap();
    let assets = project.path().join("assets");
    std::fs::create_dir(&assets).unwrap();
    let state = EditorState::for_project(project.path().into(), assets);
    (project, state)
}

fn panel(state: &EditorState, width: f32, height: f32) -> UiTree {
    let mut tree = UiTree::new();
    let root = build_chat_panel(&mut tree, state, width, height);
    tree.set_root(root);
    tree.compute_layout(width, height);
    tree
}

fn check_hit(tree: &UiTree, action: &str, width: f32) {
    let rect = crate::controls_ctx::find_named_rect(tree, action).expect(action);
    assert!(rect.width > 0.0 && rect.height > 0.0 && rect.x >= 0.0 && rect.x + rect.width <= width + 0.5,
        "{action} has invalid bounds: {rect:?}");
    let view = tree.get(tree.root().unwrap()).unwrap().computed_rect;
    assert!(rect.y >= 0.0 && rect.y + rect.height <= view.height + 0.5, "{action} outside panel: {rect:?}");
    for x in [0.15, 0.5, 0.85] {
        let hit = crate::controls_ctx::hover_name(tree, rect.x + rect.width * x, rect.y + rect.height * 0.5);
        assert_eq!(hit, action);
    }
}

fn click(tree: &UiTree, state: &mut EditorState, app: &mut me_app::App, action: &str, width: f32) {
    check_hit(tree, action, width);
    crate::control_actions::route_dynamic_click(action, false, state, app, None);
}

#[test]
fn native_chat_cancel_stop_saving_preserves_local_history_and_drafts() {
    let (project, mut state) = editor();
    state.bind_native_chat_history();
    state.agent.draft = "unsent".into();
    let mut app = me_app::App::new();
    let mut tap = |state: &mut EditorState, action: &str, height| {
        let tree = panel(state, 168.0, height);
        click(&tree, state, &mut app, action, 168.0);
    };
    tap(&mut state, "AgentPanelHistoryBtn", 300.0);
    tap(&mut state, "AgentToggleSave", 300.0);
    let file = project.path().join("Library/EditorChat/sessions-v1.json");
    let saved = std::fs::read(&file).unwrap();
    tap(&mut state, "AgentToggleSave", 300.0);
    tap(&mut state, "AgentClearCancel", 120.0);
    assert!(state.saves_chat_history());
    assert_eq!(std::fs::read(&file).unwrap(), saved);
    tap(&mut state, "AgentToggleSave", 300.0);
    tap(&mut state, "AgentStopSavingConfirm", 120.0);
    assert!(!state.saves_chat_history());
    assert_eq!(state.agent.draft, "unsent");
    tap(&mut state, "AgentClearChats", 300.0);
    tap(&mut state, "AgentClearConfirm", 120.0);
    assert!(state.agent.draft.is_empty());
}

#[test]
fn eight_sessions_and_narrow_attachment_controls_hit_the_displayed_item() {
    let (_project, mut state) = editor();
    let mut app = me_app::App::new();
    for _ in 1..8 { state.open_agent_session(None); }
    let ids: Vec<_> = state.agent.orchestrator.sessions.sessions.iter().map(|s| s.id.clone()).collect();
    let width = 168.0;
    let height = 300.0;
    for (i, id) in ids.iter().enumerate() {
        let tree = panel(&state, width, height);
        click(&tree, &mut state, &mut app, "AgentPanelHistoryBtn", width);
        for _ in state.agent.ui.session_page..i / SESSIONS_PER_PAGE {
            let tree = panel(&state, width, height);
            click(&tree, &mut state, &mut app, "AgentOlderSessions", width);
        }
        let tree = panel(&state, width, height);
        click(&tree, &mut state, &mut app, &format!("SessionSwitch_{id}"), width);
        assert_eq!(&state.agent.orchestrator.sessions.active_id, id);
        assert!(!state.agent.show_sessions_drawer);
    }

    for label in ["甲".repeat(80), "乙".repeat(80), "丙".repeat(80)] {
        state.agent.orchestrator.sessions.active_mut().attach(me_agent::ContextAttachment::File { path: label });
    }
    for _ in 0..2 {
        let tree = panel(&state, width, height);
        click(&tree, &mut state, &mut app, "AgentContextNext", width);
    }
    let session = state.agent.orchestrator.sessions.active();
    let stale = chip_action_id(&session.id, 1, &session.attachments[1]);
    let current = chip_action_id(&session.id, 2, &session.attachments[2]);
    crate::control_actions::route_dynamic_click(&stale, false, &mut state, &mut app, None);
    assert_eq!(state.agent.orchestrator.sessions.active().attachments.len(), 3);
    let tree = panel(&state, width, height);
    click(&tree, &mut state, &mut app, &current, width);
    assert_eq!(state.agent.ui.attachment_page, 1);
    assert_eq!(state.agent.orchestrator.sessions.active().attachments.len(), 2);
    let tree = panel(&state, width, height);
    click(&tree, &mut state, &mut app, "AgentContextPrevious", width);
    assert_eq!(state.agent.ui.attachment_page, 0);
}

fn dock(state: &EditorState, width: f32, height: f32) -> UiTree {
    let mut tree = UiTree::new();
    let root = build_docked_chat_panel(&mut tree, state, width, height);
    tree.set_root(root);
    tree.compute_layout(width, height);
    tree
}

#[test]
fn docked_pickers_route_edit_and_hand_provider_actions_to_the_host() {
    for (w, h) in [(144.0, 136.0), (168.0, 300.0), (246.0, 420.0), (265.0, 300.0), (310.0, 420.0), (512.0, 720.0)] {
        let mut state = EditorState::default();
        let mut app = me_app::App::new();
        let tree = dock(&state, w, h);
        assert!(rect(&tree, "AgentPanelHeader").is_none());
        assert!(rect(&tree, "AgentWelcomeTitle").is_some());
        let input = tree.iter().find(|(_, n)| n.name == "AgentPromptInput").unwrap().1;
        assert_eq!(input.accessible_label.as_deref(), Some("Local command"));
        assert!(rect(&tree, "AgentPicker").is_none());
        if w >= 265.0 { check_hit(&tree, "AgentOpenVSCode", w); }
        else { assert!(rect(&tree, "AgentOpenVSCode").is_none()); }
        let send = rect(&tree, "AgentSendBtn").unwrap();
        assert_ne!(crate::controls_ctx::hover_name(&tree, send.x + 10.0, send.y + 10.0), "AgentSendBtn");
        click(&tree, &mut state, &mut app, "AgentModeBtn", w);
        let picker = dock(&state, w, h);
        for id in ["AgentModeAsk", "AgentModeEdit", "AgentModePlan", "AgentModeAgent"] { check_hit(&picker, id, w); }
        click(&picker, &mut state, &mut app, "AgentModeEdit", w);
        assert_eq!(state.agent.orchestrator.sessions.active().mode, AgentMode::Edit);
        assert_eq!(state.focused_input, FocusedInput::AgentPrompt);
        assert!(action(&mut state, "AgentModeAgent"));
        assert_eq!(state.agent.orchestrator.sessions.active().mode, AgentMode::Edit);
        for id in ["AgentUseLocal", "AgentUseModel", "AgentUseCopilot", "AgentModelSettings", "AgentOpenVSCode"] {
            let opener = if id == "AgentOpenVSCode" { "AgentMoreBtn" } else { "AgentModelBtn" };
            let tree = dock(&state, w, h);
            click(&tree, &mut state, &mut app, opener, w);
            let picker = dock(&state, w, h);
            check_hit(&picker, id, w);
            assert_eq!(picker.iter().filter(|(_, n)| n.name == id).count(), 1);
            assert!(!action(&mut state, id));
            assert!(!dismiss(&mut state));
        }
        assert!(action(&mut state, "AgentModelBtn"));
        assert!(dismiss(&mut state));
        assert!(!dismiss(&mut state));
    }
}

#[test]
fn configured_chat_without_an_open_file_keeps_context_and_model_controls_reachable() {
    for width in [168.0, 300.0, 310.0, 386.0, 550.0] {
        let mut state = EditorState::default();
        state.agent.ui.code.model = Some(me_agent::code_chat::Config::new("https://example.test/v1", "test-model").unwrap());
        assert!(!state.code.has_document());
        let tree = dock(&state, width, 360.0);
        check_hit(&tree, "AgentContextBtn", width);
        check_hit(&tree, "AgentModelBtn", width);
        if width >= 300.0 {
            let label = rect(&tree, "AgentModelBtn::lbl").unwrap();
            assert!(label.width >= kit::measure("test-model", 12.0, FontKind::Sans), "model clipped at {width}: {label:?}");
        }
        let input = tree.iter().find(|(_, n)| n.name == "AgentPromptInput").unwrap().1;
        assert_eq!(input.accessible_label.as_deref(), Some("Type a message"));
        for host_action in ["AgentAttachSelection", "AgentAttachAsset", "AgentPickObjects", "AgentPickScripts"] {
            assert!(action(&mut state, "AgentContextBtn"));
            let picker = dock(&state, width, 360.0);
            assert!(rect(&picker, "AgentAttachCurrent").is_none());
            check_hit(&picker, host_action, width);
            assert!(!action(&mut state, host_action));
            assert!(!dismiss(&mut state));
        }

        state.agent.ui.code.picker = (0..12).map(|i| format!("Project script {i}")).collect();
        show_context_picker(&mut state);
        let picker = dock(&state, width, 360.0);
        for id in ["AgentPickEntry_0", "AgentPickEntry_4", "AgentNextContext", "AgentContextBack"] {
            check_hit(&picker, id, width);
        }
        assert!(rect(&picker, "AgentPickEntry_5").is_none());
        assert!(action(&mut state, "AgentNextContext"));
        let picker = dock(&state, width, 360.0);
        for id in ["AgentPickEntry_5", "AgentPickEntry_9", "AgentPreviousContext", "AgentNextContext"] {
            check_hit(&picker, id, width);
        }
        assert!(action(&mut state, "AgentNextContext"));
        let picker = dock(&state, width, 360.0);
        check_hit(&picker, "AgentPickEntry_11", width);
        assert!(rect(&picker, "AgentNextContext").is_none());
        assert!(action(&mut state, "AgentPreviousContext"));
        check_hit(&dock(&state, width, 360.0), "AgentPickEntry_5", width);
        assert!(!action(&mut state, "AgentPickEntry_5"));
        assert!(!dismiss(&mut state));

        assert!(action(&mut state, "AgentModelBtn"));
        check_hit(&dock(&state, width, 360.0), "AgentUseModel", width);
        assert!(!action(&mut state, "AgentSelectProfile_0"));
    }
}

#[test]
fn mixed_attachment_pagination_detaches_the_visible_object() {
    let (_project, mut state) = editor();
    let path = state.assets_root.join("script.js");
    std::fs::write(&path, "const value = 1;").unwrap();
    crate::code_editor::open(&mut state, &path);
    assistant::attach(&mut state);
    let mut app = me_app::App::new();
    for name in ["Hero", "Camera"] {
        let entity = app.world.spawn((me_scene::SceneName(name.into()), me_ecs::LocalTransform::IDENTITY)).id();
        let object = assistant::ObjectSnapshot::capture(&state, &app, entity).unwrap();
        state.agent.ui.code.objects.push(object);
    }
    let hero = state.agent.ui.code.objects[0].label.clone();
    let tree = dock(&state, 168.0, 120.0);
    check_hit(&tree, "AgentCodeDetach_0", 168.0);
    check_hit(&tree, "AgentCodeNext", 168.0);
    assert!(action(&mut state, "AgentCodeNext"));
    let tree = dock(&state, 168.0, 120.0);
    check_hit(&tree, "AgentObjectDetach_0", 168.0);
    check_hit(&tree, "AgentCodeNext", 168.0);
    assert!(action(&mut state, "AgentCodeNext"));
    let tree = dock(&state, 168.0, 120.0);
    check_hit(&tree, "AgentObjectDetach_1", 168.0);
    assert!(action(&mut state, "AgentObjectDetach_1"));
    assert_eq!(state.agent.ui.code.objects.len(), 1);
    assert_eq!(state.agent.ui.code.objects[0].label, hero);
    assert_eq!(state.agent.ui.code.context.len(), 1);
    check_hit(&dock(&state, 168.0, 120.0), "AgentObjectDetach_0", 168.0);
}

#[test]
fn scrolling_reaches_older_unicode_turns_and_stays_put_as_replies_arrive() {
    let mut state = EditorState::default();
    let session = state.agent.orchestrator.sessions.active_mut();
    let text = "甲乙🌋丁".repeat(40);
    session.push_turn(TurnRole::User, &text, vec![], None);
    for _ in 0..12 { session.push_turn(TurnRole::Assistant, "response", vec![], None); }
    let tree = dock(&state, 168.0, 280.0);
    let send_y = rect(&tree, "AgentSendBtn").unwrap().y;
    assert!(rect(&tree, "AgentScrollPosition").is_some());
    assert!(rect(&tree, "AgentLatestBtn").is_none());
    assert!(rect(&tree, "AgentHistoryLine_0").is_none());
    assert!(!scroll(&mut state, f32::NAN));
    assert!(scroll(&mut state, f32::MAX));
    assert_eq!(state.agent.ui.history_page, 1);
    let tree = dock(&state, 168.0, 280.0);
    let line = tree.iter().find(|(_, n)| n.name == "AgentHistoryLine_1").unwrap().1;
    assert!(matches!(&line.kind, WidgetKind::Label { text: rendered, .. } if rendered == &text));
    let y = line.computed_rect.y;
    state.agent.orchestrator.sessions.active_mut().push_turn(TurnRole::Assistant, "追加", vec![], None);
    let next = dock(&state, 168.0, 280.0);
    assert_eq!(rect(&next, "AgentHistoryLine_1").unwrap().y, y);
    assert_eq!(rect(&next, "AgentSendBtn").unwrap().y, send_y);
    click(&next, &mut state, &mut me_app::App::new(), "AgentLatestBtn", 168.0);
    assert_eq!(state.agent.ui.history_page, 0);
    assert!(rect(&dock(&state, 168.0, 280.0), "AgentLatestBtn").is_none());
    assert!(scroll(&mut state, 23.0) && scroll(&mut state, -23.0));
    assert_eq!(state.agent.ui.history_page, 0);
}

#[test]
fn prompt_hit_returns_utf8_offsets_and_composition_does_not_modify_the_draft() {
    let mut state = EditorState::default();
    state.focused_input = FocusedInput::AgentPrompt;
    let tree = dock(&state, 268.0, 380.0);
    let view = rect(&tree, "AgentPromptInput").unwrap();
    assert_eq!(prompt_hit(&tree, &state, [view.x, view.y]), Some(0));
    state.agent.draft = "甲🌋\n第二行".into();
    let tree = dock(&state, 268.0, 380.0);
    let view = rect(&tree, "AgentPromptInput").unwrap();
    let layout = prompt_layout(&state);
    for (i, (byte, _)) in state.agent.draft.char_indices().enumerate() {
        let caret = layout.caret_rect(i).unwrap();
        assert_eq!(prompt_hit(&tree, &state, [view.x + caret.x, view.y + caret.y + caret.height * 0.5]), Some(byte));
    }
    check_hit(&tree, "AgentPromptInput", 268.0);
    check_hit(&tree, "AgentSendBtn", 268.0);
    state.ime_preedit = "中文".into();
    let composing = dock(&state, 268.0, 380.0);
    assert!(rect(&composing, "AgentPromptInput::preedit").is_some());
    assert!(rect(&composing, "AgentPromptInput::caret").is_some());
    assert_eq!(prompt_hit(&composing, &state, [view.x, view.y]), None);
    assert_eq!(state.agent.draft, "甲🌋\n第二行");
    state.ime_preedit.clear();
    state.agent.draft = "a long draft\n".repeat(26);
    let large = dock(&state, 268.0, 380.0);
    let field = rect(&large, "AgentPromptInput").unwrap();
    let caret = rect(&large, "AgentPromptInput::caret").unwrap();
    assert!(field.height > view.height && field.height <= 90.0);
    assert!(caret.y >= field.y - 1.0 && caret.y + caret.height <= field.y + field.height + 1.0);
    assert_eq!(rect(&tree, "AgentSendBtn").unwrap().y, rect(&large, "AgentSendBtn").unwrap().y);
}

#[test]
fn code_copy_uses_the_original_block_and_rejects_stale_session_actions() {
    use crate::inspector_panel::script_console::TEST_CLIPBOARD_WRITE;
    let mut state = EditorState::default();
    let session = state.agent.orchestrator.sessions.active_mut();
    let id = session.push_turn(TurnRole::Assistant, "Here\n~~~ts\r\n\tlet x = '甲';  \r\n~~~\r\nOK", vec![], None);
    let code = format!("AgentCopyCode_{}_{id}_1", session.id);
    let turn = format!("AgentCopyTurn_{}_{id}", session.id);
    session.push_turn(TurnRole::Assistant, "Latest", vec![], None);
    let tree = dock(&state, 360.0, 620.0);
    for id in [&*code, &*turn, "AgentCopyReply"] { check_hit(&tree, id, 360.0); }
    TEST_CLIPBOARD_WRITE.set(Some(|s| s == "\tlet x = '甲';  \r\n"));
    let copied = action(&mut state, &code);
    TEST_CLIPBOARD_WRITE.set(None);
    assert!(copied);
    assert_eq!(state.agent.ui.status, "Copied code.");
    state.open_agent_session(None);
    state.agent.orchestrator.sessions.active_mut().push_turn(TurnRole::Assistant, "Other\n~~~js\nother\n~~~", vec![], None);
    TEST_CLIPBOARD_WRITE.set(Some(|_| panic!("stale clipboard action")));
    let handled = action(&mut state, &code);
    TEST_CLIPBOARD_WRITE.set(None);
    assert!(handled && state.agent.ui.status.is_empty());
}

#[test]
fn pending_scene_edits_offer_approval_or_stop_without_duplicate_send() {
    let mut state = EditorState::default();
    let mut app = crate::build_editor_app(true);
    state.agent.orchestrator.sessions.active_mut().mode = AgentMode::Edit;
    state.agent.draft = "/spawn cube".into();
    let tree = dock(&state, 168.0, 300.0);
    click(&tree, &mut state, &mut app, "AgentSendBtn", 168.0);
    let id = state.agent.ui.approval.as_ref().unwrap().id;
    let tree = dock(&state, 168.0, 300.0);
    check_hit(&tree, &format!("AgentApprove_{id}"), 168.0);
    assert!(rect(&tree, "AgentSendBtn").is_none());
    state.agent.draft = "next draft".into();
    click(&tree, &mut state, &mut app, "AgentStopBtn", 168.0);
    assert!(!state.agent_busy() && state.agent.ui.approval.is_none());
    assert_eq!(state.agent.draft, "next draft");
    check_hit(&dock(&state, 168.0, 300.0), "AgentSendBtn", 168.0);
}

#[test]
fn local_checks_are_discoverable_and_stop_keeps_the_draft_and_history() {
    let (_project, mut state) = editor();
    let mut app = me_app::App::new();
    state.agent.draft = "unsent text".into();
    let tree = dock(&state, 168.0, 300.0);
    click(&tree, &mut state, &mut app, "AgentMoreBtn", 168.0);
    let menu = dock(&state, 168.0, 300.0);
    check_hit(&menu, "AgentReplayApprovals", 168.0);
    click(&menu, &mut state, &mut app, "AgentCheckProject", 168.0);
    assert!(state.agent_busy());
    let busy = dock(&state, 168.0, 300.0);
    click(&busy, &mut state, &mut app, "AgentStopBtn", 168.0);
    assert!(!state.agent_busy());
    assert_eq!(state.agent.draft, "unsent text");
    assert!(state.agent.orchestrator.sessions.active().turns.is_empty());
    assert!(state.agent.ui.code.report.is_none());
}

#[test]
fn chat_disambiguates_same_named_code_attachments() {
    use crate::keyboard::EditorKeyInput;
    use winit::keyboard::{KeyCode, ModifiersState};

    let (_project, mut state) = editor();
    let paths = ["a/t/index.ts", "b/t/index.ts"].map(|relative| state.assets_root.join(relative));
    for path in &paths {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "first\nsecond\n").unwrap();
        assistant::attach_file(&mut state, path);
    }
    let assert_scope = |tree: &UiTree, index, title: &str, accessible: &str| {
        let name = format!("AgentCodeScope_{index}");
        let (_, scope) = tree.iter().find(|(_, node)| node.name == name).expect(&name);
        assert!(matches!(&scope.kind, WidgetKind::Label { text, .. } if text == title));
        assert_eq!(scope.accessible_label.as_deref(), Some(accessible));
        let name = format!("AgentCodeDetach_{index}");
        let (_, detach) = tree.iter().find(|(_, node)| node.name == name).expect(&name);
        assert_eq!(detach.accessible_label.as_deref(), Some(format!("Remove {title}").as_str()));
    };
    let wide = dock(&state, 360.0, 300.0);
    assert_scope(&wide, 0, "a/t · index.ts", "assets/a/t/index.ts · file · index.ts");
    assert_scope(&wide, 1, "b/t · index.ts", "assets/b/t/index.ts · file · index.ts");

    crate::code_editor::open(&mut state, &paths[0]);
    assert!(crate::code_editor::key(&mut state, EditorKeyInput { code: Some(KeyCode::KeyA), pressed: true, repeat: false, text: None }, ModifiersState::CONTROL));
    assistant::attach(&mut state);
    let mut app = me_app::App::new();
    let narrow = dock(&state, 168.0, 120.0);
    assert_scope(&narrow, 0, "a/t · L1–2 · index.ts", "assets/a/t/index.ts · L1–2 · index.ts");
    assert!(rect(&narrow, "AgentCodeScope_0").unwrap().width >= kit::measure("a/t", 12.0, FontKind::Sans));
    check_hit(&narrow, "AgentCodeDetach_0", 168.0);
    click(&narrow, &mut state, &mut app, "AgentCodeNext", 168.0);
    let narrow = dock(&state, 168.0, 120.0);
    assert_scope(&narrow, 1, "b/t · index.ts", "assets/b/t/index.ts · file · index.ts");
    click(&narrow, &mut state, &mut app, "AgentCodeDetach_1", 168.0);
    let single = dock(&state, 168.0, 120.0);
    assert_scope(&single, 0, "L1–2 · index.ts", "assets/a/t/index.ts · L1–2 · index.ts");
}

#[test]
fn narrow_chat_attaches_only_on_request_and_paginates_code_and_review() {
    let (_project, mut state) = editor();
    let mut app = me_app::App::new();
    for i in 0..4 {
        let path = state.assets_root.join(format!("script-{i}.js"));
        std::fs::write(&path, format!("const x = {i};   \n")).unwrap();
        crate::code_editor::open(&mut state, &path);
        let tree = dock(&state, 168.0, 300.0);
        assert_eq!(state.agent.ui.code.context.len(), i);
        if i == 0 {
            click(&tree, &mut state, &mut app, "AgentMoreBtn", 168.0);
            let more = dock(&state, 168.0, 300.0);
            check_hit(&more, "AgentOpenVSCode", 168.0);
            for id in ["AgentExplain", "AgentReview", "AgentFix", "AgentSuggest"] { assert!(rect(&more, id).is_none()); }
            assert!(dismiss(&mut state));
            assert!(state.agent.ui.code.context.is_empty());
            click(&tree, &mut state, &mut app, "AgentCodeAttach", 168.0);
        } else {
            click(&tree, &mut state, &mut app, "AgentContextBtn", 168.0);
            let picker = dock(&state, 168.0, 300.0);
            click(&picker, &mut state, &mut app, "AgentAttachCurrent", 168.0);
        }
        assert_eq!(state.agent.ui.code.context.len(), i + 1);
    }
    for _ in 0..3 {
        let short = dock(&state, 168.0, 120.0);
        click(&short, &mut state, &mut app, "AgentCodeNext", 168.0);
    }
    let short = dock(&state, 168.0, 120.0);
    assert!(short.iter().any(|(_, n)| n.name == "AgentCodePage" && matches!(&n.kind, WidgetKind::Label { text, .. } if text == "4/4")));
    click(&short, &mut state, &mut app, "AgentCodeDetach_3", 168.0);
    let resized = dock(&state, 168.0, 144.0);
    check_hit(&resized, "AgentCodeDetach_2", 168.0);
    click(&resized, &mut state, &mut app, "AgentCodePrevious", 168.0);
    check_hit(&dock(&state, 168.0, 144.0), "AgentCodeDetach_0", 168.0);
    let tree = dock(&state, 168.0, 360.0);
    for id in ["AgentExplain", "AgentReview", "AgentFix"] { check_hit(&tree, id, 168.0); }
    click(&tree, &mut state, &mut app, "AgentFix", 168.0);
    let tree = dock(&state, 168.0, 360.0);
    click(&tree, &mut state, &mut app, "AgentSendBtn", 168.0);
    let ids = state.agent.ui.code.changes.iter().map(|change| change.id.clone()).collect::<Vec<_>>();
    assert_eq!(ids.len(), 3);
    let first = dock(&state, 168.0, 160.0);
    click(&first, &mut state, &mut app, "AgentChangesNext", 168.0);
    let last = dock(&state, 168.0, 160.0);
    let id = &ids[2];
    check_hit(&last, &format!("AgentCodeOpen_{id}"), 168.0);
    check_hit(&last, &format!("AgentCodeApply_{id}"), 168.0);
    click(&last, &mut state, &mut app, &format!("AgentCodeReject_{id}"), 168.0);
    assert_eq!(state.agent.ui.code.changes.len(), 2);
    let tree = dock(&state, 168.0, 360.0);
    for id in &ids[..2] { check_hit(&tree, &format!("AgentCodeOpen_{id}"), 168.0); }
}

#[test]
fn long_code_only_builds_visible_chunks_and_copies_the_whole_block() {
    use crate::inspector_panel::script_console::TEST_CLIPBOARD_WRITE;
    const LINE: &str = "\tlet x = '甲';  \r\n";
    let mut state = EditorState::default();
    let session = state.agent.orchestrator.sessions.active_mut();
    let id = session.push_turn(TurnRole::Assistant, format!("~~~ts\r\n{}~~~", LINE.repeat(512)), vec![], None);
    let code = format!("AgentCopyCode_{}_{id}_0", session.id);
    let tail = dock(&state, 280.0, 300.0);
    assert!(rect(&tail, &code).is_none());
    assert!(scroll(&mut state, f32::MAX));
    let head = dock(&state, 280.0, 300.0);
    assert!(rect(&head, &code).is_some());
    for tree in [&head, &tail] {
        let mut chunks = tree.iter().filter_map(|(_, node)| match &node.kind {
            WidgetKind::Label { text, .. } if text.contains("let x") => Some(text),
            _ => None,
        });
        assert!(chunks.next().is_some_and(|text| text.lines().count() <= 16));
        assert!(chunks.count() <= 1);
    }
    TEST_CLIPBOARD_WRITE.set(Some(|s| s == LINE.repeat(512)));
    let handled = action(&mut state, &code);
    TEST_CLIPBOARD_WRITE.set(None);
    assert!(handled);
    assert_eq!(state.agent.ui.status, "Copied code.");
}
