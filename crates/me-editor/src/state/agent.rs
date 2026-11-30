//! Agent actions backed by the editor session.

use super::EditorState;
use me_agent::{AgentHost, StepOutcome};
use me_app::App;
use me_render::SceneRenderer;

impl EditorState {
    pub fn submit_agent_prompt(&mut self, prompt: String, app: &mut App, renderer: Option<&mut SceneRenderer>) {
        if prompt.trim().is_empty() {
            return;
        }
        let mut host = AgentHost { app, renderer };
        self.agent.submit_or_steer(prompt, &mut host);
        self.agent.run_to_completion(&self.agent_kernel, &mut host, 12);
        self.scene_dirty = true;
        app.tick_edit_only();
        self.log("INFO", "Agent turn completed (Ctrl+Z to revert)");
    }

    pub fn step_agent_if_running(&mut self, app: &mut App, renderer: Option<&mut SceneRenderer>) -> StepOutcome {
        let mut host = AgentHost { app, renderer };
        self.agent.step_once(&self.agent_kernel, &mut host)
    }
}
