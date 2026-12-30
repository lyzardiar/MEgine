use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Menu { Mode, Model(usize), Catalog(usize), Context, Picker(usize), More }

const MODEL_PAGE: usize = 5;
const PROFILE_PAGE: usize = 3;
const PICKER_PAGE: usize = 5;

pub(crate) fn dismiss(state: &mut EditorState) -> bool { state.agent.ui.panel.dismiss() }

pub(crate) fn show_context_picker(state: &mut EditorState) {
    if !state.agent_busy() && !state.agent.show_sessions_drawer {
        state.agent.ui.panel.menu = Some(Menu::Picker(0));
    }
}

pub(crate) fn action(state: &mut EditorState, name: &str) -> bool {
    let menu = match name {
        "AgentModeBtn" => Some(Menu::Mode),
        "AgentModelBtn" | "AgentChooseModel" => Some(assistant::copilot_index(state).map_or(Menu::Model(state.copilot_profile_index().unwrap_or(0) / PROFILE_PAGE), |i| Menu::Catalog(i / MODEL_PAGE))),
        "AgentContextBtn" => Some(Menu::Context),
        "AgentMoreBtn" => Some(Menu::More),
        _ => None,
    };
    let busy = state.agent_busy();
    let locked = busy || !state.agent.ui.code.changes.is_empty();
    if let Some(menu) = menu {
        if !state.agent.show_sessions_drawer && !busy && (!locked || matches!(menu, Menu::More | Menu::Context)) {
            let current = &mut state.agent.ui.panel.menu;
            *current = if *current == Some(menu) { None } else { Some(menu) };
        }
        return true;
    }
    let open = state.agent.ui.panel.menu.take();
    if name == "AgentDismissMenu" { return true; }
    if state.agent.show_sessions_drawer { return false; }
    if let Some(Menu::Catalog(page)) = open && !locked {
        let last = assistant::copilot_models(state).len().saturating_sub(1) / MODEL_PAGE;
        let next = match name {
            "AgentProviders" => Some(Menu::Model(state.copilot_profile_index().unwrap_or(0) / PROFILE_PAGE)),
            "AgentPreviousModels" => Some(Menu::Catalog(page.saturating_sub(1))),
            "AgentNextModels" => Some(Menu::Catalog((page + 1).min(last))),
            _ => None,
        };
        if next.is_some() {
            state.agent.ui.panel.menu = next;
            return true;
        }
    }
    let next = match (open, name) {
        (Some(Menu::Picker(_)), "AgentContextBack") => Some(Menu::Context),
        (Some(Menu::Picker(page)), "AgentPreviousContext") => Some(Menu::Picker(page.saturating_sub(1))),
        (Some(Menu::Picker(page)), "AgentNextContext") => {
            let last = state.agent.ui.code.picker.len().saturating_sub(1) / PICKER_PAGE;
            Some(Menu::Picker((page + 1).min(last)))
        }
        (Some(Menu::Model(page)), "AgentPreviousProfiles") if !locked => Some(Menu::Model(page.saturating_sub(1))),
        (Some(Menu::Model(page)), "AgentNextProfiles") if !locked => {
            let last = state.copilot_profile_labels().len().saturating_sub(1) / PROFILE_PAGE;
            Some(Menu::Model((page + 1).min(last)))
        }
        _ => None,
    };
    if !busy && next.is_some() {
        state.agent.ui.panel.menu = next;
        return true;
    }
    if let Some(mode) = AgentMode::ALL.into_iter().find(|&mode| mode_id(mode) == name) {
        if open == Some(Menu::Mode) && !locked {
            state.agent.orchestrator.sessions.active_mut().mode = mode;
            state.focused_input = FocusedInput::AgentPrompt;
            state.persist_chat_history();
        }
        return true;
    }
    match name {
        "AgentLatestBtn" => state.agent.ui.history_page = 0,
        "AgentCheckProject" | "AgentReplayApprovals" if open == Some(Menu::More) && !busy => {
            use assistant::checks::{Check, start};
            let check = if name == "AgentCheckProject" { Check::Project } else { Check::Approvals };
            if let Err(error) = start(state, check) { state.agent.ui.status = error; }
        }
        "AgentAttachCurrent" | "AgentWelcomeAttach" if !busy => assistant::attach(state),
        _ if name.starts_with("AgentObjectDetach_") => {
            let objects = &mut state.agent.ui.code.objects;
            if !busy && let Ok(index) = name["AgentObjectDetach_".len()..].parse::<usize>() && index < objects.len() {
                objects.remove(index);
                state.agent.ui.status.clear();
            }
        }
        "AgentCodePrevious" | "AgentCodeNext" => {
            let last = composer::attachment_count(state).saturating_sub(1);
            let page = &state.agent.ui.panel.context_page;
            let current = page.get().min(last);
            page.set(if name == "AgentCodeNext" { (current + 1).min(last) } else { current.saturating_sub(1) });
        }
        _ if name.starts_with("AgentCopyCode_") || name.starts_with("AgentCopyTurn_") => messages::copy(state, name),
        // The host owns provider changes, VS Code, prompt actions and edit review.
        _ => return false,
    }
    true
}

fn mode_id(mode: AgentMode) -> &'static str {
    match mode {
        AgentMode::Ask => "AgentModeAsk", AgentMode::Plan => "AgentModePlan",
        AgentMode::Edit => "AgentModeEdit", AgentMode::Agent => "AgentModeAgent",
    }
}

pub(super) fn mode_icon(mode: AgentMode) -> char {
    match mode {
        AgentMode::Ask => MESSAGE, AgentMode::Plan => ic::LIST,
        AgentMode::Edit => ic::PENCIL, AgentMode::Agent => BOT,
    }
}

impl Menu {
    pub(super) fn build(self, tree: &mut UiTree, state: &EditorState, parent: UiNodeId, side: f32, width: f32, bottom: f32) {
        let code = &state.agent.ui.code;
        let github = assistant::copilot_enabled(state);
        let local = !github && code.model.is_none();
        let mut items = Vec::new();
        let ids: Vec<String>;
        let profiles: Vec<String>;
        match self {
            Self::Mode => {
                let current = state.agent.orchestrator.sessions.active().mode;
                for mode in AgentMode::ALL {
                    let title = if width < 215.0 { mode.label() } else { match mode {
                        AgentMode::Agent => "Agent   Review and run tools",
                        AgentMode::Ask => "Ask   Read only",
                        AgentMode::Plan => "Plan   Read only",
                        AgentMode::Edit => "Edit   Review changes",
                    }};
                    items.push((mode_id(mode), mode_icon(mode), title, current == mode));
                }
            }
            Self::Model(page) => {
                profiles = state.copilot_profile_labels();
                let selected = state.copilot_profile_index().filter(|&i| i < profiles.len());
                let start = page.min(profiles.len().saturating_sub(1) / PROFILE_PAGE) * PROFILE_PAGE;
                let end = (start + PROFILE_PAGE).min(profiles.len());
                items.push(("AgentUseLocal", ic::TERMINAL, "Local tools", local));
                items.push(("AgentUseModel", ic::GLOBE, "Configured model", !github && !local && selected.is_none()));
                ids = (start..end).map(|i| format!("AgentSelectProfile_{i}")).collect();
                for (i, id) in (start..end).zip(&ids) {
                    items.push((id.as_str(), ic::GLOBE, profiles[i].as_str(), !github && !local && selected == Some(i)));
                }
                if start > 0 { items.push(("AgentPreviousProfiles", UP, "Previous configs", false)); }
                if end < profiles.len() { items.push(("AgentNextProfiles", DOWN, "More configs", false)); }
                items.push(("AgentUseCopilot", BOT, "GitHub Copilot", github));
                items.push(("AgentModelSettings", ic::SETTINGS, "Model settings", false));
            }
            Self::Catalog(page) => {
                let models = assistant::copilot_models(state);
                let start = (page * MODEL_PAGE).min(models.len());
                let end = (start + MODEL_PAGE).min(models.len());
                let selected = assistant::copilot_index(state);
                ids = (start..end).map(|i| format!("AgentSelectModel_{i}")).collect();
                for (i, id) in ids.iter().enumerate() {
                    items.push((id.as_str(), BOT, models[start + i].name.as_str(), selected == Some(start + i)));
                }
                if start > 0 { items.push(("AgentPreviousModels", UP, "Previous models", false)); }
                if end < models.len() { items.push(("AgentNextModels", DOWN, "More models", false)); }
                items.push(("AgentProviders", LEFT, "Providers", false));
            }
            Self::Context => {
                items.push(("AgentAttachSelection", ic::BOX, "Selected scene objects", false));
                items.push(("AgentAttachAsset", ic::FILE_CODE_2, "Selected project asset", false));
                if state.code.has_document() { items.push(("AgentAttachCurrent", ic::FILE_CODE_2, "Open file or selection", false)); }
                items.push(("AgentPickObjects", ic::SEARCH, "Browse scene objects", false));
                items.push(("AgentPickScripts", ic::SEARCH, "Browse project scripts", false));
                if local && code.context.is_empty() && code.changes.is_empty() {
                    items.push(("AgentAttachBtn", ic::BOX, "Local scene reference", false));
                }
            }
            Self::Picker(page) => {
                let start = page.min(code.picker.len().saturating_sub(1) / PICKER_PAGE) * PICKER_PAGE;
                let end = (start + PICKER_PAGE).min(code.picker.len());
                ids = (start..end).map(|i| format!("AgentPickEntry_{i}")).collect();
                for (i, id) in (start..end).zip(&ids) {
                    items.push((id.as_str(), ic::PLUS, code.picker[i].as_str(), false));
                }
                if code.picker.is_empty() { items.push(("AgentPickerEmpty", ic::INFO, "No matching items", false)); }
                if start > 0 { items.push(("AgentPreviousContext", UP, "Previous items", false)); }
                if end < code.picker.len() { items.push(("AgentNextContext", DOWN, "More items", false)); }
                items.push(("AgentContextBack", LEFT, "Add context", false));
            }
            Self::More => {
                if local && !code.setup {
                    items.push(("AgentCheckProject", ic::SHIELD_CHECK, "Check current project (read-only)", false));
                    items.push(("AgentReplayApprovals", ic::LIST, "Replay approvals (CPU)", false));
                }
                items.push(("AgentOpenVSCode", ic::APP_WINDOW, "Open in VS Code Chat", false));
                if code.changes.is_empty() { items.push(("AgentModelSettings", ic::SETTINGS, "Model settings", false)); }
            }
        }
        if items.is_empty() || bottom < 1.0 { return; }
        let menu_width = width.min(255.0);
        let item_h = ((bottom - 6.0) / items.len() as f32).floor().clamp(1.0, 26.0);
        let height = item_h * items.len() as f32 + 6.0;
        let dismiss = tree.spawn("AgentDismissMenu", WidgetKind::Panel, UiStyle {
            absolute_pos: Some([0.0, 0.0]), width: Some(width + 2.0 * side), height: Some(bottom), popup: true, ..Default::default()
        });
        tree.add_child(parent, dismiss);
        let x = if self == Self::More { width - menu_width } else { 0.0 };
        let popup = tree.spawn("AgentPicker", WidgetKind::Panel, UiStyle {
            absolute_pos: Some([side + x, (bottom - height).max(0.0)]), width: Some(menu_width), height: Some(height),
            padding: 3.0, gap: 0.0, fill_color: pk::INPUT, border_width: 1.0, border_color: pk::HOVER,
            corner_radius: 5.0, clip_children: true, ..Default::default()
        });
        tree.add_child(dismiss, popup);
        for (id, glyph, title, selected) in items {
            let caption = match id {
                "AgentCheckProject" if width < 235.0 => "Project check",
                "AgentReplayApprovals" if width < 190.0 => "CPU replay",
                "AgentOpenVSCode" if width < 154.0 => "VS Code Chat",
                "AgentUseModel" if width < 145.0 => "Configured",
                "AgentModelSettings" if width < 140.0 => "Settings",
                _ => title,
            };
            let lead = (width >= 185.0 || selected && width >= 145.0).then_some(if selected { ic::CHECK } else { glyph });
            let enabled = id != "AgentPickerEmpty" && !(state.is_playing && matches!(id, "AgentCheckProject" | "AgentReplayApprovals"));
            let btn = kit::text_btn(tree, state, id, lead, caption, false, item_h, false, selected, if enabled { pk::HI } else { pk::MUTED });
            tree.get_mut(btn).unwrap().style.width = Some((menu_width - 6.0).max(1.0));
            enable(tree, btn, title, enabled);
            tree.add_child(popup, btn);
        }
    }
}
