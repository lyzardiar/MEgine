//! Agent actions backed by the editor session.

use super::EditorState;
use me_agent::{AgentHost, AgentRunState, StepOutcome};
use me_app::App;
use me_render::SceneRenderer;
use me_scene::TransactionLog;

fn checkpoint(app: &App) -> Option<u64> {
    app.world.get_resource::<TransactionLog>().and_then(TransactionLog::last_undo_id)
}

impl EditorState {
    pub fn submit_agent_prompt(&mut self, prompt: String, app: &mut App, renderer: Option<&mut SceneRenderer>) {
        if prompt.trim().is_empty() {
            return;
        }
        let before = checkpoint(app);
        let mut host = AgentHost { app, renderer };
        self.agent.submit_or_steer(prompt, &mut host);
        self.agent.run_to_completion(&self.agent_kernel, &mut host, 12);
        if checkpoint(app) != before {
            self.scene_dirty = true;
            app.tick_edit_only();
            self.log("INFO", "Agent updated the scene");
        } else if self.agent.run_state == AgentRunState::Running {
            self.log("INFO", "Agent is still running");
        } else {
            self.log("INFO", "Agent finished without a scene transaction");
        }
    }

    pub fn step_agent_if_running(&mut self, app: &mut App, renderer: Option<&mut SceneRenderer>) -> StepOutcome {
        let before = (self.agent.run_state == AgentRunState::Running).then(|| checkpoint(app));
        let mut host = AgentHost { app, renderer };
        let outcome = self.agent.step_once(&self.agent_kernel, &mut host);
        if before.is_some_and(|id| id != checkpoint(app)) { self.scene_dirty = true; }
        outcome
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agent_read_only_and_denied_turns_preserve_the_scene_dirty_flag() {
        let mut state = EditorState::default();
        let mut app = crate::build_editor_app(true);
        state.agent.sessions.active_mut().mode = me_agent::AgentMode::Ask;
        state.scene_dirty = false;
        state.submit_agent_prompt("/perf".into(), &mut app, None);
        assert!(!state.scene_dirty);
        state.submit_agent_prompt("/spawn cube".into(), &mut app, None);
        assert!(!state.scene_dirty);
        state.scene_dirty = true;
        state.submit_agent_prompt("/perf".into(), &mut app, None);
        assert!(state.scene_dirty);
    }
}
