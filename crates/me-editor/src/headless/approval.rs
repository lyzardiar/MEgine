use super::{EditorState, LocalTransform, Path, SceneName, build_editor_app, chat};
use me_agent::AgentRunState;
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
    verify_local_edit(&mut state, &mut app, stop).map_err(|error| error.to_string())?;
    Ok("CPU approval replay PASS · Ask/Plan read-only · cancel · approve once · 2 transactions · undo/redo · restored".into())
}

/// The CPU verifier and M3 exercise the same Chat approval and transaction path.
pub(super) fn verify_local_edit(state: &mut EditorState, app: &mut me_app::App, stop: &AtomicBool) -> Result<(), Box<dyn std::error::Error>> {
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
    state.cancel_agent("Cancelled by replay.");
    require(!state.agent_busy() && state.agent.ui.approval.is_none(), "Cancel left an edit pending.")?;
    require(state.submit_agent_prompt(prompt.into(), app, None), "Could not stage a new edit.")?;
    let approval = state.agent.ui.approval.as_ref().ok_or("Expected a scene approval.")?;
    require(approval.edits.len() == 2, "Expected a spawn and ground snap.")?;
    let id = approval.id;
    state.approve_agent(cancelled, app, None);
    require(state.agent.ui.approval.as_ref().is_some_and(|a| a.id == id), "An obsolete approval was accepted.")?;
    require(depth(app) == before && cube_y(app)?.is_none(), "The scene changed before approval.")?;
    running()?;
    state.approve_agent(id, app, None);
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
