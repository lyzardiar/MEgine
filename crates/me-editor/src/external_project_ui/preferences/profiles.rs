use super::{Dialog, EditorState, Preferences, Saved, State, Tab, persist};
use me_agent::code_chat::Config;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[cfg(test)]
mod tests;

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct LegacyProfile { endpoint: String, model: String }

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Profile {
    pub(super) id: u64,
    endpoint: String,
    model: String,
}

impl Profile {
    fn config(&self, key: &str) -> Result<Config, String> { Config::new(&self.endpoint, &self.model)?.with_api_key(key) }
}

pub(super) fn migrate(saved: &mut Saved) {
    if let Some(profile) = saved.copilot.take() && saved.copilot_profiles.is_empty() {
        saved.copilot_profiles.push(Profile { id: 1, endpoint: profile.endpoint, model: profile.model });
        saved.copilot_active = Some(1);
    }
    let mut ids = HashSet::new();
    saved.copilot_profiles.retain(|profile| ids.insert(profile.id));
    saved.copilot_active = saved.copilot_active.filter(|id| ids.contains(id));
}

struct SessionKey { endpoint: String, key: String }

type ProbePoll = Box<dyn FnMut() -> Option<Result<String, String>> + Send>;

#[derive(Default)]
enum Probe {
    #[default]
    Idle,
    Running { poll: ProbePoll, keyed: bool },
    Passed,
    Failed(&'static str),
}

#[derive(Default)]
pub(super) struct Session {
    keys: HashMap<u64, SessionKey>,
    draft: Option<u64>,
    clear_key: bool,
    confirm_delete: bool,
    probe: Probe,
}

impl Preferences {
    pub(in crate::external_project_ui) fn open_copilot_draft(&mut self, id: Option<u64>) {
        let profile = self.saved.copilot_profiles.iter().find(|profile| Some(profile.id) == id);
        self.copilot_session.draft = profile.map(|profile| profile.id);
        self.endpoint = profile.map_or_else(String::new, |profile| profile.endpoint.clone());
        self.model = profile.map_or_else(String::new, |profile| profile.model.clone());
        self.key_draft.clear();
        self.copilot_session.clear_key = false;
        self.copilot_session.confirm_delete = false;
        self.cancel_copilot_probe();
    }

    pub(in crate::external_project_ui) fn field(&mut self, id: &str) -> Option<(&mut String, usize)> {
        if !matches!(id, "PrefEndpoint" | "PrefModel" | "PrefApiKey") { return None; }
        self.cancel_copilot_probe();
        self.copilot_session.confirm_delete = false;
        match id {
            "PrefEndpoint" => {
                self.key_draft.clear();
                Some((&mut self.endpoint, 2048))
            }
            "PrefModel" => Some((&mut self.model, 256)),
            _ => Some((&mut self.key_draft, 4096)),
        }
    }

    fn stored_key(&self, id: u64, endpoint: &str) -> &str {
        self.copilot_session.keys.get(&id).filter(|key| key.endpoint == endpoint).map_or("", |key| &key.key)
    }

    fn draft_key(&self) -> &str {
        let entered = self.key_draft.trim();
        if !entered.is_empty() { return entered; }
        if self.copilot_session.clear_key { return ""; }
        self.copilot_session.draft.map_or("", |id| self.stored_key(id, normalize_endpoint(&self.endpoint)))
    }

    pub(in crate::external_project_ui) fn has_api_key(&self) -> bool { !self.draft_key().is_empty() }

    fn active_index(&self) -> Option<usize> {
        self.saved.copilot_profiles.iter().position(|profile| Some(profile.id) == self.saved.copilot_active)
    }

    fn draft_index(&self) -> Option<usize> {
        self.saved.copilot_profiles.iter().position(|profile| Some(profile.id) == self.copilot_session.draft)
    }

    pub(in crate::external_project_ui) fn profile_position(&self) -> (Option<usize>, usize, bool, bool) {
        let draft = self.draft_index();
        let active = self.active_index();
        (draft, self.saved.copilot_profiles.len(), draft.is_some() && draft == active, active.is_some())
    }

    pub(in crate::external_project_ui) fn confirming_profile_delete(&self) -> bool { self.copilot_session.confirm_delete }

    fn labels(&self) -> Vec<String> {
        let mut labels: Vec<_> = self.saved.copilot_profiles.iter().map(|profile| {
            profile.config("").map_or_else(|_| "Invalid profile".into(), |config| config.label())
        }).collect();
        let mut counts = HashMap::new();
        for label in &labels { *counts.entry(label.clone()).or_insert(0) += 1; }
        for (index, label) in labels.iter_mut().enumerate() {
            if counts[label.as_str()] > 1 { *label = format!("{label} ({})", index + 1); }
        }
        labels
    }

    fn profile_config(&self, profile: &Profile) -> Result<Config, String> {
        profile.config(self.stored_key(profile.id, &profile.endpoint))
    }

    fn draft_config(&self) -> Result<Config, String> {
        if self.endpoint.trim().is_empty() { return Err("Enter an API endpoint.".into()); }
        if self.model.trim().is_empty() { return Err("Enter a model ID.".into()); }
        Config::new(normalize_endpoint(&self.endpoint), self.model.trim())?.with_api_key(self.draft_key())
    }

    pub(in crate::external_project_ui) fn cancel_copilot_probe(&mut self) { self.copilot_session.probe = Probe::Idle; }

    pub(in crate::external_project_ui) fn copilot_probe_status(&self) -> (&'static str, bool) {
        match self.copilot_session.probe {
            Probe::Idle => ("", false),
            Probe::Running { .. } => ("Waiting for the model…", true),
            Probe::Passed => ("Connection succeeded.", false),
            Probe::Failed(message) => (message, false),
        }
    }

    fn start_probe(&mut self, start: impl FnOnce(&Config) -> Result<ProbePoll, String>) -> Result<(), String> {
        self.cancel_copilot_probe();
        let config = self.draft_config()?;
        let keyed = self.has_api_key();
        self.copilot_session.probe = match start(&config) {
            Ok(poll) => Probe::Running { poll, keyed },
            Err(_) => Probe::Failed("Could not start the connection test."),
        };
        Ok(())
    }

    fn tick_probe(&mut self) -> bool {
        let Probe::Running { poll, keyed } = &mut self.copilot_session.probe else { return false; };
        let Some(result) = poll() else { return false; };
        self.copilot_session.probe = match result {
            Ok(_) => Probe::Passed,
            Err(error) => Probe::Failed(probe_failure(&error, *keyed)),
        };
        true
    }
}

impl EditorState {
    pub(crate) fn copilot_profile_labels(&self) -> Vec<String> { self.external_projects.preferences.labels() }

    pub(crate) fn copilot_profile_index(&self) -> Option<usize> { self.external_projects.preferences.active_index() }

    pub(crate) fn copilot_profiles_locked(&self) -> bool {
        self.agent_busy() || !self.agent.ui.code.changes.is_empty() || self.agent.ui.approval.is_some()
    }

    pub(crate) fn select_copilot_profile(&mut self, index: usize) -> Result<Config, String> {
        if self.copilot_profiles_locked() { return Err(PROFILE_LOCKED.into()); }
        select_profile(&mut self.external_projects, index)
    }

    pub(crate) fn copilot_config(&self) -> Result<Config, String> {
        let prefs = &self.external_projects.preferences;
        match prefs.active_index() {
            Some(index) => prefs.profile_config(&prefs.saved.copilot_profiles[index]),
            None => Config::from_env(),
        }
    }

    pub(crate) fn tick_copilot_probe(&mut self) -> bool {
        let ui = &mut self.external_projects;
        if !matches!(ui.dialog, Some(Dialog::Settings)) || ui.preferences.tab != Tab::Copilot {
            ui.preferences.cancel_copilot_probe();
            return false;
        }
        let changed = ui.preferences.tick_probe();
        if changed && ui.focus == "PrefCopilotCancelTest" { ui.focus("PrefCopilotTest"); }
        changed
    }

    pub(crate) fn copilot_probe_running(&self) -> bool {
        let ui = &self.external_projects;
        matches!(ui.dialog, Some(Dialog::Settings)) && ui.preferences.tab == Tab::Copilot && ui.preferences.copilot_probe_status().1
    }
}

fn normalize_endpoint(endpoint: &str) -> &str { endpoint.trim().trim_end_matches('/') }

const PROFILE_LOCKED: &str = "Finish the request or review pending changes before switching profiles.";

fn probe_failure(error: &str, keyed: bool) -> &'static str {
    if error == "The model request timed out." { return "Connection test timed out."; }
    let status = error.strip_prefix("The model API returned HTTP ").and_then(|value| value.split_once('.'))
        .and_then(|(code, _)| code.parse::<u16>().ok());
    match status {
        Some(401) if keyed => "API key rejected. Replace it and retry.",
        Some(401) => "Enter an API key and test again.",
        Some(403) => "Access denied. Check model permissions.",
        Some(404) => "Check the API endpoint and model ID.",
        Some(429) => "Rate limited. Try again later.",
        Some(500..=599) => "Model service failed. Try again later.",
        _ => "Connection failed. Check API settings.",
    }
}

fn select_profile(ui: &mut State, index: usize) -> Result<Config, String> {
    let prefs = &ui.preferences;
    let profile = prefs.saved.copilot_profiles.get(index).ok_or("That model profile no longer exists.")?;
    let config = prefs.profile_config(profile)?;
    let mut saved = prefs.saved.clone();
    saved.copilot_active = Some(profile.id);
    persist(ui, saved)?;
    Ok(config)
}

fn apply(ui: &mut State, activate: bool) -> Result<(), String> {
    let prefs = &ui.preferences;
    prefs.draft_config()?;
    let mut saved = prefs.saved.clone();
    let id = match prefs.copilot_session.draft {
        Some(id) => id,
        None => saved.copilot_profiles.iter().map(|profile| profile.id).max().unwrap_or(0).checked_add(1).ok_or("Could not assign a model profile ID.")?,
    };
    let endpoint = normalize_endpoint(&prefs.endpoint).to_owned();
    let profile = Profile { id, endpoint: endpoint.clone(), model: prefs.model.trim().into() };
    if let Some(index) = prefs.draft_index() { saved.copilot_profiles[index] = profile; }
    else { saved.copilot_profiles.push(profile); }
    if activate { saved.copilot_active = Some(id); }
    let key = prefs.draft_key().to_owned();
    persist(ui, saved)?;
    if key.is_empty() { ui.preferences.copilot_session.keys.remove(&id); }
    else { ui.preferences.copilot_session.keys.insert(id, SessionKey { endpoint, key }); }
    ui.preferences.open_copilot_draft(Some(id));
    Ok(())
}

fn delete(ui: &mut State) -> Result<bool, String> {
    let prefs = &ui.preferences;
    let Some(index) = prefs.draft_index().filter(|_| prefs.copilot_session.confirm_delete) else { return Ok(false); };
    let mut saved = prefs.saved.clone();
    let id = saved.copilot_profiles.remove(index).id;
    let was_active = saved.copilot_active == Some(id);
    if was_active { saved.copilot_active = None; }
    let next = saved.copilot_profiles.get(index).or_else(|| saved.copilot_profiles.last()).map(|profile| profile.id);
    persist(ui, saved)?;
    ui.preferences.copilot_session.keys.remove(&id);
    ui.preferences.open_copilot_draft(next);
    Ok(was_active || ui.preferences.saved.copilot_profiles.is_empty())
}

fn reset(ui: &mut State) -> Result<(), String> {
    let mut saved = ui.preferences.saved.clone();
    saved.copilot_active = None;
    persist(ui, saved)?;
    ui.preferences.open_copilot_draft(None);
    Ok(())
}

pub(super) fn command(name: &str, state: &mut EditorState) -> bool {
    let locked = state.copilot_profiles_locked();
    let ui = &mut state.external_projects;
    if ui.preferences.tab != Tab::Copilot { return false; }
    let prefs = &mut ui.preferences;
    let (index, count, active, _) = prefs.profile_position();
    let changed = match name {
        "PrefEndpoint" | "PrefModel" | "PrefApiKey" => return true,
        "PrefClearKey" => {
            prefs.key_draft.clear();
            prefs.copilot_session.clear_key = true;
            prefs.cancel_copilot_probe();
            return true;
        }
        "PrefCopilotPrevious" | "PrefCopilotNext" => {
            let profiles = &prefs.saved.copilot_profiles;
            let index = match (prefs.draft_index(), name) {
                (Some(index), "PrefCopilotPrevious") => index.checked_sub(1),
                (Some(index), _) => Some(index + 1),
                (None, "PrefCopilotPrevious") => profiles.len().checked_sub(1),
                (None, _) => Some(0),
            };
            if let Some(id) = index.and_then(|index| profiles.get(index)).map(|profile| profile.id) { prefs.open_copilot_draft(Some(id)); }
            return true;
        }
        "PrefCopilotNew" => { prefs.open_copilot_draft(None); ui.focus("PrefEndpoint"); return true; }
        "PrefCopilotDelete" => {
            prefs.copilot_session.confirm_delete = prefs.draft_index().is_some();
            prefs.cancel_copilot_probe();
            ui.focus("PrefCopilotKeep");
            return true;
        }
        "PrefCopilotKeep" => { prefs.copilot_session.confirm_delete = false; ui.focus("PrefCopilotDelete"); return true; }
        "PrefCopilotTest" => {
            ui.error = prefs.start_probe(|config| {
                let mut request = config.test_connection()?;
                Ok(Box::new(move || request.poll()))
            }).err();
            if prefs.copilot_probe_status().1 { ui.focus("PrefCopilotCancelTest"); }
            return true;
        }
        "PrefCopilotCancelTest" => { prefs.cancel_copilot_probe(); ui.focus("PrefCopilotTest"); return true; }
        "PrefCopilotUse" | "PrefCopilotReset" if locked => {
            ui.error = Some(PROFILE_LOCKED.into());
            return true;
        }
        "PrefCopilotSave" if locked && active => Err(PROFILE_LOCKED.into()),
        "PrefCopilotConfirmDelete" if locked && (active || count == 1) => Err(PROFILE_LOCKED.into()),
        "PrefCopilotSave" => apply(ui, !locked).map(|()| (!locked).then_some(true)),
        "PrefCopilotUse" => {
            let Some(index) = index else { return true; };
            let id = prefs.copilot_session.draft;
            select_profile(ui, index).map(|_| { ui.preferences.open_copilot_draft(id); Some(true) })
        }
        "PrefCopilotReset" => reset(ui).map(|()| Some(false)),
        "PrefCopilotConfirmDelete" => delete(ui).map(|removed_active| removed_active.then_some(false)),
        _ => return false,
    };
    match changed {
        Ok(Some(enabled)) => crate::code_editor::assistant::configured_profile_changed(state, enabled),
        Ok(None) => {}
        Err(error) => ui.error = Some(error),
    }
    true
}
