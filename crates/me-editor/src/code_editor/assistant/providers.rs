//! Selecting a remote provider starts a new history boundary. Discovery never sends the draft.
use super::{EditorState, Reply};
use me_agent::code_chat::{Request, copilot::{self, Model}};

#[derive(Default)]
pub(super) struct Catalog {
    pub(super) models: Vec<Model>,
    selected: usize,
}

impl Catalog {
    fn current(&self) -> Option<&Model> { self.models.get(self.selected) }

    pub(super) fn request(&self, payload: Vec<(String, String)>) -> Result<Request, String> {
        let model = self.current().ok_or("Select GitHub Copilot again to load models, or open VS Code Chat.")?;
        copilot::chat(&model.id, payload)
    }
}

pub(crate) fn copilot_enabled(state: &EditorState) -> bool { state.agent.ui.code.copilot.is_some() }

pub(crate) fn copilot_label(state: &EditorState) -> &str {
    state.agent.ui.code.copilot.as_ref().and_then(Catalog::current).map_or("GitHub Copilot", |m| m.name.as_str())
}

pub(crate) fn copilot_models(state: &EditorState) -> &[Model] {
    state.agent.ui.code.copilot.as_ref().map_or(&[], |c| c.models.as_slice())
}

pub(crate) fn copilot_index(state: &EditorState) -> Option<usize> {
    let catalog = state.agent.ui.code.copilot.as_ref()?;
    catalog.current().map(|_| catalog.selected)
}

pub(super) fn discovered(state: &mut EditorState, result: Result<Vec<Model>, String>) {
    let Some(catalog) = &mut state.agent.ui.code.copilot else { return };
    state.agent.ui.status = match result {
        Ok(models) if !models.is_empty() => {
            catalog.models = models;
            catalog.selected = 0;
            "GitHub Copilot ready. Select a model to change it.".into()
        }
        Ok(_) => "No GitHub Copilot models are available.".into(),
        Err(error) => error,
    };
}

pub(super) fn action(state: &mut EditorState, name: &str) -> bool {
    let code = &mut state.agent.ui.code;
    if let Some(index) = name.strip_prefix("AgentSelectModel_") {
        if !code.changes.is_empty() { return true; }
        if let Some(catalog) = &mut code.copilot && let Ok(i) = index.parse::<usize>() && i < catalog.models.len() {
            catalog.selected = i;
            state.agent.ui.status.clear();
        }
        return true;
    }
    if !matches!(name, "AgentProvider" | "AgentUseLocal" | "AgentUseModel" | "AgentUseCopilot") { return false; }
    if !code.changes.is_empty() { return true; }
    if name == "AgentProvider" && code.setup {
        code.setup = false;
        state.agent.ui.status.clear();
        return true;
    }
    let local = name == "AgentUseLocal" || name == "AgentProvider" && (code.model.is_some() || code.copilot.is_some());
    code.history_start = state.agent.orchestrator.sessions.active().turns.len();
    code.copilot = None;
    code.model = None;
    code.setup = false;
    code.reply = Reply::Answer;
    state.agent.ui.status.clear();
    if name == "AgentUseCopilot" {
        code.copilot = Some(Catalog::default());
        match copilot::models() {
            Ok(request) => {
                code.reply = Reply::Models;
                code.request = Some(request);
                state.agent.ui.status = "Loading GitHub Copilot models…".into();
            }
            Err(error) => state.agent.ui.status = error,
        }
    } else if local {
        state.agent.ui.status = "Using local tools.".into();
    } else {
        match state.copilot_config() {
            Ok(config) => state.agent.ui.code.model = Some(config),
            Err(error) => {
                state.agent.ui.status = error;
                state.agent.ui.code.setup = true;
            }
        }
    }
    true
}
