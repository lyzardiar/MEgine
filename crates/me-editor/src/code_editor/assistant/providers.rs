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

fn reset_provider(state: &mut EditorState) {
    let code = &mut state.agent.ui.code;
    code.history_start = state.agent.orchestrator.sessions.active().turns.len();
    code.copilot = None;
    code.model = None;
    code.report = None;
    code.setup = false;
    code.reply = Reply::Answer;
    state.agent.ui.status.clear();
}

fn use_profile(state: &mut EditorState, result: Result<super::Config, String>) {
    reset_provider(state);
    match result {
        Ok(config) => state.agent.ui.code.model = Some(config),
        Err(error) => {
            state.agent.ui.status = error;
            state.agent.ui.code.setup = true;
        }
    }
}

pub(crate) fn configured_profile_changed(state: &mut EditorState, enabled: bool) {
    if enabled {
        let config = state.copilot_config();
        use_profile(state, config);
    } else if state.agent.ui.code.model.is_some() || state.agent.ui.code.setup {
        reset_provider(state);
        state.agent.ui.status = "Profile cleared. Using local tools.".into();
    }
}

pub(super) fn action(state: &mut EditorState, name: &str) -> bool {
    let profile = name.strip_prefix("AgentSelectProfile_");
    let model = name.strip_prefix("AgentSelectModel_");
    if profile.is_none() && model.is_none() && !matches!(name, "AgentProvider" | "AgentUseLocal" | "AgentUseModel" | "AgentUseCopilot") { return false; }
    if state.copilot_profiles_locked() { return true; }
    if let Some(index) = profile {
        if let Ok(i) = index.parse::<usize>() {
            let config = state.select_copilot_profile(i);
            use_profile(state, config);
        }
        return true;
    }
    let code = &mut state.agent.ui.code;
    if let Some(index) = model {
        if let Some(catalog) = &mut code.copilot && let Ok(i) = index.parse::<usize>() && i < catalog.models.len() && catalog.selected != i {
            catalog.selected = i;
            code.history_start = state.agent.orchestrator.sessions.active().turns.len();
            state.agent.ui.status.clear();
        }
        return true;
    }
    let local = name == "AgentUseLocal" || name == "AgentProvider" && (code.setup || code.model.is_some() || code.copilot.is_some());
    if !local && name != "AgentUseCopilot" {
        configured_profile_changed(state, true);
        return true;
    }
    reset_provider(state);
    let code = &mut state.agent.ui.code;
    if name == "AgentUseCopilot" {
        code.copilot = Some(Catalog::default());
        match copilot::models() {
            Ok(request) => {
                code.reply = Reply::Models;
                state.agent.ui.code.request = Some(super::Pending::new(state, request));
                state.agent.ui.status = "Loading GitHub Copilot models…".into();
            }
            Err(error) => state.agent.ui.status = error,
        }
    } else {
        state.agent.ui.status = "Using local tools.".into();
    }
    true
}
