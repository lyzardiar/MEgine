use super::{EditorState, LocalTransform, Path, SceneName, build_editor_app, chat};
use crate::controls::EditorInputController;
use crate::keyboard::EditorKeyInput;
use crate::state::{ActiveModal, FocusedInput, OpenMenu};
use me_agent::AgentRunState;
use winit::event::{ElementState, MouseButton};
use winit::keyboard::{KeyCode, ModifiersState};
use std::sync::atomic::{AtomicBool, Ordering};

/// A fresh world and temporary editor state. No renderer, active project mount or saved chats.
pub(crate) fn replay_chat_approval(project: Option<&Path>, stop: &AtomicBool) -> Result<String, String> {
    use crate::code_editor::assistant::checks::local_directory;
    if stop.load(Ordering::Relaxed) { return Err("Replay cancelled.".into()); }
    let temp = std::env::temp_dir();
    if !local_directory(&temp) || project.is_some_and(|root| !local_directory(root)) { return Err("Expected a local replay directory.".into()); }
    let temp = temp.canonicalize().map_err(|_| "Cannot resolve the temporary directory.")?;
    if !local_directory(&temp) || project.is_some_and(|root| temp.ancestors().any(|dir| me_project::same_directory(root, dir))) {
        return Err("Replay needs a local temporary directory outside the current project.".into());
    }
    let _parent = me_project::pin_plain_directory(&temp).map_err(|_| "Cannot access the temporary directory.")?;
    let stage = me_project::StagingDir::new(&temp).map_err(|_| "Cannot isolate the replay.")?;
    std::fs::create_dir(stage.path().join("assets")).map_err(|_| "Cannot prepare the replay scene.")?;
    let mut state = EditorState::for_replay(stage.path());
    if stop.load(Ordering::Relaxed) { return Err("Replay cancelled.".into()); }
    let mut app = build_editor_app(true);
    app.tick_edit_only();
    state.open_dock_panel("copilot", "AI Chat", &["inspector", "lighting"]);
    state.focused_input = FocusedInput::AgentPrompt;
    let mut input = EditorInputController::default();
    verify_edit(&mut state, &mut app, stop, Some(&mut input)).map_err(|error| error.to_string())?;
    Ok("CPU approval replay PASS · Ask/Plan read-only · keyboard focus/cancel · approve once · 2 transactions · undo/redo · restored".into())
}

/// The CPU verifier and M3 exercise the same Chat approval and transaction path.
pub(super) fn verify_local_edit(state: &mut EditorState, app: &mut me_app::App, stop: &AtomicBool) -> Result<(), Box<dyn std::error::Error>> {
    verify_edit(state, app, stop, None)
}

fn verify_edit(state: &mut EditorState, app: &mut me_app::App, stop: &AtomicBool, mut keyboard: Option<&mut EditorInputController>) -> Result<(), Box<dyn std::error::Error>> {
    use chat::require;
    use me_agent::AgentMode;
    use me_scene::TransactionLog;

    fn cube_y(app: &mut me_app::App) -> Result<Option<f32>, &'static str> {
        let mut query = app.world.query::<(&SceneName, &LocalTransform)>();
        let mut cubes = query.iter(&app.world).filter(|(name, _)| name.0 == "AgentCube");
        let y = cubes.next().map(|(_, transform)| transform.translation[1]);
        if cubes.next().is_some() { return Err("The same plan ran more than once."); }
        Ok(y)
    }

    let prompt = "spawn red cube & ground snap";
    let running = || require(!stop.load(Ordering::Relaxed), "Replay cancelled.");
    let depth = |app: &me_app::App| app.world.resource::<TransactionLog>().undo_len();
    let before = depth(app);
    require(state.agent.orchestrator.sessions.active().mode == AgentMode::Ask, "Expected Ask mode.")?;
    for mode in [AgentMode::Ask, AgentMode::Plan] {
        running()?;
        state.agent.orchestrator.sessions.active_mut().mode = mode;
        require(state.submit_agent_prompt(prompt.into(), app, None), "Read-only request failed.")?;
        require(state.agent.orchestrator.run_state == AgentRunState::Completed && state.agent.ui.approval.is_none(), "Read-only mode staged an edit.")?;
        require(depth(app) == before && cube_y(app)?.is_none(), "Read-only mode changed the scene.")?;
    }

    running()?;
    state.agent.orchestrator.sessions.active_mut().mode = AgentMode::Edit;
    require(state.submit_agent_prompt(prompt.into(), app, None), "Could not stage a cancellable edit.")?;
    let cancelled = state.agent.ui.approval.as_ref().ok_or("Expected a cancellable approval.")?.id;
    if let Some(input) = keyboard.as_deref_mut() {
        tap(input, state, app, KeyCode::Tab, false);
        verify_focus(state, "AgentStopBtn", cancelled)?;
        tap(input, state, app, KeyCode::Space, false);
    } else { state.cancel_agent("Cancelled by replay."); }
    require(!state.agent_busy() && state.agent.ui.approval.is_none(), "Cancel left an edit pending.")?;
    if let Some(input) = keyboard.as_deref_mut() {
        let session = state.agent.orchestrator.sessions.active_id.clone();
        state.open_agent_session(None);
        state.open_agent_session(Some(&session));
        require(state.submit_agent_prompt(prompt.into(), app, None), "Could not stage an Escape test.")?;
        tap(input, state, app, KeyCode::Escape, false);
        require(state.agent.ui.approval.is_none(), "Escape did not cancel approval.")?;
    }
    require(state.submit_agent_prompt(prompt.into(), app, None), "Could not stage a new edit.")?;
    let approval = state.agent.ui.approval.as_ref().ok_or("Expected a scene approval.")?;
    require(approval.edits.len() == 2, "Expected a spawn and ground snap.")?;
    let id = approval.id;
    state.approve_agent(cancelled, app, None);
    require(state.agent.ui.approval.as_ref().is_some_and(|a| a.id == id), "An obsolete approval was accepted.")?;
    require(depth(app) == before && cube_y(app)?.is_none(), "The scene changed before approval.")?;
    running()?;
    if let Some(input) = keyboard {
        verify_keyboard_activation(input, state, app, id)?;
    } else { state.approve_agent(id, app, None); }
    require(state.agent.ui.approval.is_none() && state.agent.orchestrator.run_state == AgentRunState::Completed, "Approval did not complete.")?;
    require(depth(app) == before + 2, "Expected exactly two transactions.")?;
    let snapped = cube_y(app)?.ok_or("Missing approved cube.")?;
    require(snapped.is_finite() && snapped < 2.0, "Expected a grounded cube.")?;
    state.approve_agent(id, app, None);
    require(depth(app) == before + 2 && cube_y(app)? == Some(snapped), "Repeated approval changed the scene.")?;

    // Redo of the spawn creates a fresh entity. The snap must follow it.
    running()?;
    require(state.undo(app).as_deref() == Some("agent_ground_snap") && cube_y(app)? == Some(2.0), "Undo snap failed.")?;
    require(state.undo(app).as_deref() == Some("agent_spawn_AgentCube") && cube_y(app)?.is_none(), "Undo spawn failed.")?;
    require(state.redo(app).as_deref() == Some("agent_spawn_AgentCube") && cube_y(app)? == Some(2.0), "Redo spawn failed.")?;
    require(state.redo(app).as_deref() == Some("agent_ground_snap") && cube_y(app)? == Some(snapped), "Redo snap failed.")?;
    require(state.undo(app).is_some() && state.undo(app).is_some() && depth(app) == before && cube_y(app)?.is_none(), "Scene restoration failed.")?;
    state.agent.orchestrator.sessions.active_mut().mode = AgentMode::Ask;
    Ok(())
}

fn tap(input: &mut EditorInputController, state: &mut EditorState, app: &mut me_app::App, code: KeyCode, shift: bool) {
    input.modifiers = if shift { ModifiersState::SHIFT } else { ModifiersState::empty() };
    input.route_key(EditorKeyInput { code: Some(code), pressed: true, repeat: false, text: None }, state, app, None);
    input.route_key(EditorKeyInput { code: Some(code), pressed: false, repeat: false, text: None }, state, app, None);
    input.modifiers = ModifiersState::empty();
}

fn approval_tree(state: &EditorState) -> me_ui::UiTree {
    let mut tree = me_ui::UiTree::new();
    let root = crate::agent_panel::build_docked_chat_panel(&mut tree, state, 360.0, 360.0);
    tree.set_root(root);
    tree.compute_layout(360.0, 360.0);
    tree
}

fn verify_focus(state: &EditorState, focused: &str, id: u64) -> Result<(), Box<dyn std::error::Error>> {
    let tree = approval_tree(state);
    let apply = format!("AgentApprove_{id}");
    for name in [apply.as_str(), "AgentStopBtn"] {
        let (_, node) = tree.iter().find(|(_, node)| node.name == name).ok_or("Approval button is missing.")?;
        let ring = node.style.border_width >= 2.0 && node.style.border_color == crate::theme_ext::pk::ACCENT;
        chat::require(ring == (focused == name), format!("Unexpected focus outline on {name}."))?;
    }
    Ok(())
}

fn verify_keyboard_activation(input: &mut EditorInputController, state: &mut EditorState, app: &mut me_app::App, id: u64) -> Result<(), Box<dyn std::error::Error>> {
    let apply = format!("AgentApprove_{id}");
    let pending = |state: &EditorState| chat::require(state.agent.ui.approval.as_ref().is_some_and(|approval| approval.id == id), "A key activated approval without explicit focus.");
    verify_focus(state, "", id)?;
    tap(input, state, app, KeyCode::Enter, false);
    pending(state)?;

    tap(input, state, app, KeyCode::Tab, true);
    verify_focus(state, &apply, id)?;
    input.handle_window_focus_lost(state, app);
    state.game_window_focus(app, true);
    state.focused_input = FocusedInput::AgentPrompt;
    verify_focus(state, "", id)?;
    tap(input, state, app, KeyCode::Enter, false);
    pending(state)?;

    tap(input, state, app, KeyCode::Tab, false);
    verify_focus(state, "AgentStopBtn", id)?;
    tap(input, state, app, KeyCode::Tab, false);
    verify_focus(state, &apply, id)?;
    let tree = approval_tree(state);
    let prompt = crate::controls_ctx::find_named_rect(&tree, "AgentPromptInput").ok_or("Chat input is missing.")?;
    input.cursor_px = [prompt.x + 4.0, prompt.y + prompt.height * 0.5];
    for edge in [ElementState::Pressed, ElementState::Released] {
        input.handle_mouse_button(MouseButton::Left, edge, &tree, state, app, None);
    }
    verify_focus(state, "", id)?;
    tap(input, state, app, KeyCode::Space, false);
    pending(state)?;

    for blocker in 0..4 {
        tap(input, state, app, KeyCode::Tab, true);
        verify_focus(state, &apply, id)?;
        match blocker {
            0 => state.open_menu = OpenMenu::File,
            1 => state.active_modal = ActiveModal::ProjectSettings,
            2 => state.is_playing = true,
            _ => state.agent.show_sessions_drawer = true,
        }
        tap(input, state, app, KeyCode::Enter, false);
        state.open_menu = OpenMenu::None;
        state.active_modal = ActiveModal::None;
        state.is_playing = false;
        state.agent.show_sessions_drawer = false;
        state.focused_input = FocusedInput::AgentPrompt;
        pending(state)?;
        verify_focus(state, "", id)?;
    }

    tap(input, state, app, KeyCode::Tab, true);
    state.ime_preedit = "拼音".into();
    tap(input, state, app, KeyCode::Enter, false);
    state.ime_preedit.clear();
    pending(state)?;
    verify_focus(state, "", id)?;
    tap(input, state, app, KeyCode::Tab, true);
    verify_focus(state, &apply, id)?;
    input.route_key(EditorKeyInput { code: Some(KeyCode::Enter), pressed: true, repeat: true, text: None }, state, app, None);
    pending(state)?;
    tap(input, state, app, KeyCode::Enter, false);
    Ok(())
}
