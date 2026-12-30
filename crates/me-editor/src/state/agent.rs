//! Local scene tools and optional code chat share the same native conversation.

use super::EditorState;
use crate::code_editor::assistant::{self, Pending};
use me_agent::{AgentHost, AgentKernel, AgentMode, AgentOrchestrator, AgentRunState, AgentSandboxConfig, StepOutcome, TurnRole};
use me_app::App;
use me_render::SceneRenderer;
use me_scene::TransactionLog;
use std::collections::HashMap;

mod history;

pub(crate) struct AgentState {
    pub(crate) orchestrator: AgentOrchestrator,
    pub(crate) ui: AgentUi,
    pub(crate) kernel: AgentKernel,
    pub(crate) draft: String,
    pub(crate) show_sessions_drawer: bool,
}

impl Default for AgentState {
    fn default() -> Self {
        let mut orchestrator = AgentOrchestrator::new();
        orchestrator.sessions.active_mut().mode = AgentMode::Ask;
        Self { orchestrator, ui: Default::default(), kernel: AgentKernel::new(AgentSandboxConfig::default()), draft: String::new(), show_sessions_drawer: false }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ChatErase {
    SavedCopy,
    Conversations,
}

#[derive(Default)]
pub(crate) struct AgentUi {
    pub(crate) code: crate::code_editor::assistant::Chat,
    pub(crate) approval: Option<Approval>,
    pub(crate) status: String,
    pub(crate) session_page: usize,
    // Zero follows the latest reply. Otherwise store the top pixel plus one, even during streaming.
    pub(crate) history_page: usize,
    pub(crate) panel: crate::agent_panel::PanelState,
    pub(crate) attachment_page: usize,
    history: Option<history::Binding>,
    pub(crate) history_error: String,
    pub(crate) pending_erase: Option<ChatErase>,
    drafts: HashMap<String, String>,
    approval_sequence: u64,
    scene_request: Option<SceneRequest>,
}

struct SceneRequest {
    session: String,
    turn: u64,
    path: Option<std::path::PathBuf>,
    checkpoint: Option<(Option<u64>, usize, usize)>,
}

pub(crate) struct Approval {
    pub(crate) id: u64,
    pub(crate) edits: Vec<String>,
    checkpoint: Option<(Option<u64>, usize, usize)>,
    scene: Pending<Option<std::path::PathBuf>>,
}

fn checkpoint(app: &App) -> Option<(Option<u64>, usize, usize)> {
    app.world.get_resource::<TransactionLog>().map(|log| (log.last_undo_id(), log.undo_len(), log.redo_len()))
}

impl EditorState {
    pub(crate) fn bind_native_chat_history(&mut self) {
        self.agent.orchestrator = me_agent::AgentOrchestrator::new();
        self.agent.orchestrator.sessions = history::empty_sessions();
        self.agent.ui = AgentUi::default();
        self.agent.draft.clear();
        self.agent.show_sessions_drawer = false;
        match history::Binding::open(&self.project_root) {
            Ok((binding, sessions)) => {
                if let Some(sessions) = sessions { self.agent.orchestrator.sessions = sessions; }
                self.agent.ui.history = Some(binding);
            }
            Err(e) => self.agent.ui.history_error = format!("Saved chats unavailable: {e}"),
        }
    }

    pub(crate) fn chat_history_available(&self) -> bool { self.agent.ui.history.is_some() }

    pub(crate) fn saves_chat_history(&self) -> bool {
        self.agent.ui.history.as_ref().is_some_and(|h| h.enabled)
    }

    fn write_chat_history(&mut self, sessions: Option<&me_agent::AgentSessionStore>) -> bool {
        let Some(history) = &mut self.agent.ui.history else { return false };
        match history.save(&self.project_root, sessions, false) {
            Ok(()) => { self.agent.ui.history_error.clear(); true }
            Err(e) => { self.agent.ui.history_error = format!("Chat history not saved: {e}"); false }
        }
    }

    pub(crate) fn persist_chat_history(&mut self) {
        let running = self.agent_busy();
        if let Some(history) = &mut self.agent.ui.history && history.enabled {
            match history.save(&self.project_root, Some(&self.agent.orchestrator.sessions), running) {
                Ok(()) => self.agent.ui.history_error.clear(),
                Err(e) => self.agent.ui.history_error = format!("Chat history not saved: {e}"),
            }
        }
    }

    pub(crate) fn toggle_chat_history(&mut self) {
        if self.agent_busy() || !self.agent.show_sessions_drawer { return; }
        if self.saves_chat_history() {
            self.agent.ui.pending_erase = Some(ChatErase::SavedCopy);
            return;
        }
        if self.agent.ui.pending_erase.is_none() { self.set_chat_saving(true); }
    }

    pub(crate) fn confirm_stop_chat_saving(&mut self) {
        if self.agent_busy() || !self.agent.show_sessions_drawer || !self.saves_chat_history()
            || self.agent.ui.pending_erase != Some(ChatErase::SavedCopy) { return; }
        self.agent.ui.pending_erase = None;
        self.set_chat_saving(false);
    }

    fn set_chat_saving(&mut self, enabled: bool) {
        let Some(history) = &mut self.agent.ui.history else { return };
        match history.save(&self.project_root, enabled.then_some(&self.agent.orchestrator.sessions), false) {
            Ok(()) => {
                self.agent.ui.history_error.clear();
                self.agent.ui.status = if !enabled { "Saved copy erased. Chats stay in this window." }
                    else { "Sent conversations are saved in this project's Library." }.into();
            }
            Err(e) => self.agent.ui.history_error = format!("Chat history setting unchanged: {e}"),
        }
    }

    pub(crate) fn clear_chat_history(&mut self) {
        if self.agent_busy() || !self.agent.show_sessions_drawer
            || self.agent.ui.pending_erase != Some(ChatErase::Conversations) { return; }
        self.agent.ui.pending_erase = None;
        let sessions = history::empty_sessions();
        if self.saves_chat_history() && !self.write_chat_history(Some(&sessions)) { return; }
        self.agent.orchestrator.sessions = sessions;
        self.agent.draft.clear();
        self.agent.ui.drafts.clear();
        self.code.review = None;
        self.agent.ui.code = Default::default();
        self.agent.ui.panel = Default::default();
        self.agent.ui.history_page = 0;
        self.agent.ui.session_page = 0;
        self.agent.ui.attachment_page = 0;
        self.agent.ui.status = "Cleared conversations in this window.".into();
    }

    pub(crate) fn toggle_chat_drawer(&mut self) {
        self.agent.ui.panel.dismiss();
        self.agent.show_sessions_drawer = !self.agent.show_sessions_drawer;
        self.agent.ui.pending_erase = None;
        if self.agent.show_sessions_drawer {
            let active = self.agent.orchestrator.sessions.sessions.iter().position(|s| s.id == self.agent.orchestrator.sessions.active_id).unwrap_or(0);
            self.agent.ui.session_page = active / crate::agent_panel::SESSIONS_PER_PAGE;
            if self.focused_input == super::FocusedInput::AgentPrompt { self.focused_input = super::FocusedInput::None; }
        }
    }

    pub(crate) fn agent_busy(&self) -> bool {
        let code = &self.agent.ui.code;
        self.agent.orchestrator.run_state == AgentRunState::Running || code.request.is_some() || code.check.is_some() || code.apply.is_some()
    }

    pub(crate) fn send_agent_draft(&mut self, app: &mut App, renderer: Option<&mut SceneRenderer>) {
        if self.submit_agent_prompt(self.agent.draft.clone(), app, renderer) { self.agent.draft.clear(); self.agent.ui.code.clear_prompt(); }
    }

    pub fn submit_agent_prompt(&mut self, prompt: String, app: &mut App, renderer: Option<&mut SceneRenderer>) -> bool {
        if prompt.trim().is_empty() { return false; }
        self.agent.ui.panel.dismiss();
        if self.is_playing {
            self.agent.ui.status = "Stop Play to use local AI Chat.".into();
            return false;
        }
        if self.agent_busy() {
            self.agent.ui.status = "Finish or stop the current request. Your draft is still here.".into();
            return false;
        }
        if let Some(result) = assistant::checks::submit(self, &prompt) {
            if let Err(error) = result { self.agent.ui.status = error; return false; }
            return true;
        }
        if let Err(error) = self.agent.ui.code.objects.iter().try_for_each(|object| object.validate(self, app)) {
            self.agent.ui.status = error;
            return false;
        }
        self.agent.ui.code.report = None;
        if prompt.split_whitespace().next() == Some("/scene") && !assistant::copilot_enabled(self) && let Some(config) = &self.agent.ui.code.model {
            if self.agent.orchestrator.sessions.active().mode != AgentMode::Agent || !self.agent.ui.code.context.is_empty() || !self.agent.ui.code.objects.is_empty() {
                self.agent.ui.status = "Use Agent mode and remove attachments for a scene request.".into();
                return false;
            }
            let request = match config.start_scene(prompt.trim_start()["/scene".len()..].trim()) {
                Ok(request) => request,
                Err(error) => { self.agent.ui.status = error; return false; }
            };
            let session = self.agent.orchestrator.sessions.active_mut();
            let before = checkpoint(app);
            let turn = session.push_turn(TurnRole::User, prompt, Vec::new(), before.map(|(_, depth, _)| depth));
            self.agent.ui.scene_request = Some(SceneRequest { session: session.id.clone(), turn, checkpoint: before, path: self.active_scene_path.clone() });
            self.agent.ui.code.request = Some(Pending::new(self, request));
            self.agent.ui.status = "Planning a local scene action…".into();
            self.agent.ui.history_page = 0;
            self.persist_chat_history();
            return true;
        }
        if let Some(result) = assistant::submit(self, &prompt) {
            if let Err(error) = result { self.agent.ui.status = error; return false; }
            self.persist_chat_history();
            return true;
        }
        let mut host = AgentHost { app, renderer };
        self.agent.orchestrator.submit_or_steer(prompt, &mut host);
        self.review_or_run(host.app, host.renderer);
        true
    }

    fn review_or_run(&mut self, app: &mut App, renderer: Option<&mut SceneRenderer>) {
        self.agent.ui.history_page = 0;
        let edits: Vec<_> = self.agent.orchestrator.pending_scene_edits(&self.agent.kernel).into_iter().map(str::to_owned).collect();
        if edits.is_empty() {
            self.run_agent(app, renderer, 12);
        } else {
            crate::agent_panel::approval_keys::clear(self);
            self.agent.ui.approval_sequence += 1;
            let scene = Pending::new(self, self.active_scene_path.clone());
            self.agent.ui.approval = Some(Approval { id: self.agent.ui.approval_sequence, edits, checkpoint: checkpoint(app), scene });
            self.agent.ui.status = "Review the scene edits before applying them.".into();
        }
        self.persist_chat_history();
    }

    pub(crate) fn approve_agent(&mut self, id: u64, app: &mut App, renderer: Option<&mut SceneRenderer>) {
        if self.discard_stale_agent_work() { return; }
        let Some(approval) = self.agent.ui.approval.as_ref().filter(|approval| approval.id == id) else { return; };
        if self.is_playing || !self.agent_busy() || approval.checkpoint != checkpoint(app) || approval.scene.task != self.active_scene_path {
            self.cancel_agent("Scene or play state changed. Send the request again to review a new plan.");
            return;
        }
        self.agent.ui.approval = None;
        crate::agent_panel::approval_keys::clear(self);
        self.run_agent(app, renderer, 12);
        self.persist_chat_history();
    }

    pub(crate) fn cancel_agent(&mut self, reason: &str) {
        if !self.agent_busy() || self.discard_stale_agent_work() { return; }
        if self.agent.ui.code.check.take().is_some() || self.agent.ui.code.apply.take().is_some() {
            self.agent.ui.status = "Local operation stopped.".into();
            return;
        }
        self.agent.ui.scene_request = None;
        let reason = if self.agent.ui.code.request.take().is_some() { "Model request stopped." }
            else { self.agent.orchestrator.cancel_run(); reason };
        self.agent.ui.approval = None;
        crate::agent_panel::approval_keys::clear(self);
        self.agent.ui.status = reason.into();
        self.agent.orchestrator.sessions.active_mut().push_turn(me_agent::TurnRole::System, reason, Vec::new(), None);
        self.persist_chat_history();
    }

    fn run_agent(&mut self, app: &mut App, renderer: Option<&mut SceneRenderer>, steps: usize) {
        let before = checkpoint(app);
        self.agent.orchestrator.run_to_completion(&self.agent.kernel, &mut AgentHost { app, renderer }, steps);
        self.update_agent_result(app, before);
    }

    fn update_agent_result(&mut self, app: &mut App, before: Option<(Option<u64>, usize, usize)>) {
        if checkpoint(app) != before {
            self.scene_dirty = true;
            app.tick_edit_only();
            self.check_scene_savepoint(app);
        }
        self.agent.ui.status = match self.agent.orchestrator.run_state {
            AgentRunState::Running => "Running local tools…",
            AgentRunState::Completed => "Finished. See tool results in the conversation.",
            AgentRunState::Cancelled => "Stopped. Completed scene edits remain in scene Undo history.",
            AgentRunState::Idle | AgentRunState::Paused => return,
        }.into();
    }

    // Never append a cancellation turn or persist a result into a different project or session.
    fn discard_stale_agent_work(&mut self) -> bool {
        let code = &self.agent.ui.code;
        let stale = code.request.as_ref().is_some_and(|job| !job.current(self)) || code.check.as_ref().is_some_and(|job| !job.current(self))
            || code.apply.as_ref().is_some_and(|job| !job.current(self)) || self.agent.ui.approval.as_ref().is_some_and(|approval| !approval.scene.current(self));
        if !stale { return false; }
        if self.agent.ui.approval.take().is_some() {
            crate::agent_panel::approval_keys::clear(self);
            self.agent.orchestrator.cancel_run();
        }
        self.agent.ui.code.request = None;
        self.agent.ui.code.check = None;
        self.agent.ui.code.apply = None;
        self.agent.ui.scene_request = None;
        self.agent.ui.status.clear();
        true
    }

    pub fn step_agent_if_running(&mut self, app: &mut App, renderer: Option<&mut SceneRenderer>) -> StepOutcome {
        crate::agent_panel::approval_keys::clear_unavailable(self);
        self.tick_copilot_probe();
        if self.agent.ui.code.report.as_ref().is_some_and(|report| !report.current(self)) { self.agent.ui.code.report = None; }
        if self.discard_stale_agent_work() { return StepOutcome::Cancelled; }
        if !self.agent_busy() || self.agent.ui.approval.is_some() { return StepOutcome::Idle; }
        if self.is_playing {
            self.cancel_agent("Stopped while Play is active.");
            return StepOutcome::Cancelled;
        }
        if self.agent.ui.code.check.is_some() { return assistant::checks::poll(self); }
        if let Some(pending) = self.agent.ui.code.apply.take() {
            let (id, hunk) = pending.task;
            assistant::apply_with_objects(self, app, &id, hunk);
            return StepOutcome::Completed;
        }
        if self.agent.ui.scene_request.is_some() {
            use me_agent::code_chat::Completion;
            let Some(response) = self.agent.ui.code.request.as_mut().and_then(|req| req.task.poll_completion()) else { return StepOutcome::Idle; };
            self.agent.ui.code.request = None;
            let request = self.agent.ui.scene_request.take().unwrap();
            let session = self.agent.orchestrator.sessions.active();
            if request.session != session.id || session.mode != AgentMode::Agent || session.turns.last().map(|t| t.id) != Some(request.turn)
                || request.path != self.active_scene_path || request.checkpoint != checkpoint(app)
            {
                self.agent.ui.status = "Scene or chat changed. Request the scene action again.".into();
                return StepOutcome::Cancelled;
            }
            let result = response.and_then(|completion| match completion {
                Completion::Text(text) => Ok(Some(text)),
                Completion::Models(_) => Err("Expected a scene response.".into()),
                Completion::Scene(proposal) => self.agent.orchestrator.stage_scene_tool(proposal, request.checkpoint.map_or(0, |c| c.1)).map(|_| None),
            });
            match result {
                Ok(None) => self.review_or_run(app, renderer),
                Ok(Some(answer)) => {
                    self.agent.orchestrator.sessions.active_mut().push_turn(TurnRole::Assistant, answer, Vec::new(), None);
                    self.agent.ui.status.clear();
                    self.persist_chat_history();
                }
                Err(error) => { self.agent.ui.status = error; }
            }
            return if self.agent_busy() { StepOutcome::Idle } else { StepOutcome::Completed };
        }
        if self.agent.ui.code.request.is_some() { return assistant::poll(self, app); }
        let before = checkpoint(app);
        let mut host = AgentHost { app, renderer };
        let outcome = self.agent.orchestrator.step_once(&self.agent.kernel, &mut host);
        self.update_agent_result(app, before);
        self.persist_chat_history();
        outcome
    }

    pub(crate) fn open_agent_session(&mut self, id: Option<&str>) {
        if self.agent_busy() { return; }
        self.agent.ui.panel.dismiss();
        let old = self.agent.orchestrator.sessions.active_id.clone();
        if id == Some(old.as_str()) {
            self.agent.show_sessions_drawer = false;
            self.agent.ui.pending_erase = None;
            self.focused_input = super::FocusedInput::AgentPrompt;
            return;
        }
        if id.is_none() && self.agent.orchestrator.sessions.sessions.len() >= me_agent::session::MAX_STORED_SESSIONS {
            self.agent.ui.status = "The 40-session limit is reached. Select an existing session.".into();
            return;
        }
        if let Some(id) = id {
            if !self.agent.orchestrator.sessions.switch_to(id) { return; }
        } else {
            self.agent.orchestrator.sessions.new_session("mengine/local-agent").mode = AgentMode::Ask;
        }
        self.code.review = None;
        self.agent.ui.code = Default::default();
        self.agent.ui.drafts.insert(old, std::mem::take(&mut self.agent.draft));
        self.agent.draft = self.agent.ui.drafts.remove(&self.agent.orchestrator.sessions.active_id).unwrap_or_default();
        self.agent.ui.panel = Default::default();
        self.focused_input = super::FocusedInput::AgentPrompt;
        self.agent.ui.history_page = 0;
        self.agent.ui.attachment_page = 0;
        self.agent.ui.status.clear();
        self.agent.ui.pending_erase = None;
        self.agent.show_sessions_drawer = false;
        self.persist_chat_history();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agent_read_only_and_denied_turns_preserve_the_scene_dirty_flag() {
        let mut state = EditorState::default();
        let mut app = crate::build_editor_app(true);
        state.agent.orchestrator.sessions.active_mut().mode = AgentMode::Ask;
        state.scene_dirty = false;
        state.submit_agent_prompt("/perf".into(), &mut app, None);
        assert!(!state.scene_dirty);
        state.submit_agent_prompt("/spawn cube".into(), &mut app, None);
        assert!(!state.scene_dirty);
        state.scene_dirty = true;
        state.submit_agent_prompt("/perf".into(), &mut app, None);
        assert!(state.scene_dirty);
    }

    #[test]
    fn native_agent_approves_mutations_and_preserves_busy_or_play_drafts() {
        let mut state = EditorState::default();
        let mut app = crate::build_editor_app(true);
        state.agent.orchestrator.sessions.active_mut().mode = AgentMode::Edit;
        state.agent.draft = "/spawn cube".into();
        let before = checkpoint(&app);
        state.send_agent_draft(&mut app, None);
        let approval = state.agent.ui.approval.as_ref().unwrap().id;
        assert_eq!(state.step_agent_if_running(&mut app, None), StepOutcome::Idle);
        assert_eq!(checkpoint(&app), before);
        state.agent.draft = "next draft".into();
        state.send_agent_draft(&mut app, None);
        assert_eq!(state.agent.draft, "next draft");
        state.open_agent_session(None);
        assert_eq!(state.agent.orchestrator.sessions.sessions.len(), 1);
        state.approve_agent(approval + 1, &mut app, None);
        assert_eq!(checkpoint(&app), before);
        state.approve_agent(approval, &mut app, None);
        assert_ne!(checkpoint(&app), before);
        assert!(state.scene_dirty);
        state.is_playing = true;
        state.send_agent_draft(&mut app, None);
        assert_eq!(state.agent.draft, "next draft");
    }

    #[test]
    fn native_agent_stops_unapproved_edits_and_restores_each_session_draft() {
        let mut state = EditorState::default();
        let mut app = crate::build_editor_app(true);
        state.agent.orchestrator.sessions.active_mut().mode = AgentMode::Agent;
        let first = state.agent.orchestrator.sessions.active_id.clone();
        state.agent.draft = "first session draft".into();
        state.open_agent_session(None);
        let second = state.agent.orchestrator.sessions.active_id.clone();
        state.agent.draft = "another draft".into();
        state.open_agent_session(Some(&first));
        assert_eq!(state.agent.draft, "first session draft");
        let before = checkpoint(&app);
        assert!(state.submit_agent_prompt("/spawn sphere".into(), &mut app, None));
        let approval = state.agent.ui.approval.as_ref().unwrap().id;
        state.cancel_agent("Cancelled in test");
        state.approve_agent(approval, &mut app, None);
        assert_eq!(checkpoint(&app), before);
        state.open_agent_session(Some(&second));
        assert_eq!(state.agent.draft, "another draft");
    }
}
