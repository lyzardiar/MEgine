//! Dynamic row, tree, and AI chat control click routing.

use super::{
    App, AssetFavorite, ContextAttachment, EditorState, Entity, FocusPanel, SCENE_ROOT_KEY,
    SceneRenderer, ZOOM_MIN, audio, click_asset, inspect_asset, toggle_dir, toggle_set,
};

pub fn route_dynamic_click(
    other: &str,
    dbl: bool,
    state: &mut EditorState,
    app: &mut App,
    renderer: Option<&mut SceneRenderer>,
) {
    // Lighting rows are separate controls, but select through the same draft guards and
    // hierarchy reveal as an entity row.
    let light_row = other.strip_prefix("LightingSunSelect_").map(|bits| ("Sun", bits))
        .or_else(|| other.strip_prefix("LightingSelect_")?.split_once('_'))
        .or_else(|| other.strip_prefix("Btn_Lighting2dSelect@").map(|bits| ("2D", bits)));
    let light_selection = if let Some((kind, bits)) = light_row {
        let Some(entity) = bits.parse().ok().and_then(Entity::try_from_bits) else { return };
        let valid = match kind {
            "Sun" => crate::lighting_panel::find_sun_entity(app) == Some(entity),
            "Directional" => app.world.get::<me_render::DirectionalLight>(entity).is_some(),
            "Point" => app.world.get::<me_render::PointLight>(entity).is_some(),
            "Spot" => app.world.get::<me_render::SpotLight>(entity).is_some(),
            "2D" => app.world.get::<me_render::Light2D>(entity).is_some(),
            _ => false,
        };
        if !valid { return; }
        Some(format!("EntityRow_{bits}"))
    } else {
        None
    };
    let other = light_selection.as_deref().unwrap_or(other);
    if crate::project_panel::pathnav::command(other, state, app) { return; }
    if crate::font_importer::guard_dynamic(other, dbl, state) || crate::sprite_draft_leave::guard_dynamic(other, dbl, state) || crate::localization_table_ui::guard_dynamic(other, dbl, state) { return; }
    if (other.starts_with("Fav_") || matches!(other, "AssetDir_Root" | "ProjDir_Root")) && state.selected_asset.is_some() {
        if audio::importer::guard(state, audio::importer::Deferred::Command(other.into())) { return; }
        audio::importer::invalidate_preview(state, app);
        state.audio.draft = None;
    }
    if crate::project_panel::favorites::is_activation(other) { crate::project_panel::favorites::activate(other, state, app); return; }
    match other {
        "Fold_Hierarchy" => { state.fold_hierarchy = !state.fold_hierarchy; return; }
        "Fold_SceneRoot" => { toggle_set(&mut state.collapsed_nodes, SCENE_ROOT_KEY); return; }
        "HierSceneRoot" | "HierarchyBody" | "HierarchyNoResults" => {
            audio::actions::select(state, app, None, FocusPanel::Hierarchy);
            return;
        }
        "HierCollapseAll" => {
            let all: Vec<u64> = app.world.query_filtered::<Entity, me_ecs::With<me_ecs::ParentEntity>>().iter(&app.world).filter_map(|e| app.world.get::<me_ecs::ParentEntity>(e).map(|p| p.0.to_bits())).collect();
            state.collapsed_nodes.extend(all);
            crate::panels::hierarchy_search::reset_scroll(state);
            return;
        }
        "Fold_Assets" => { state.fold_assets = !state.fold_assets; return; }
        "AssetCancelRefreshBtn" => { state.cancel_asset_refresh(); return; }
        "AssetCollapseAll" => {
            state.project_folders.cancel_reveal();
            let root = state.assets_root.clone();
            state.expanded_dirs.clear();
            state.expanded_dirs.insert(root);
            state.assets_scroll = 0.0;
            state.project_folders.scroll.set(0.0);
            return;
        }
        "AssetFold_Root" => { toggle_dir(state, state.assets_root.clone()); return; }
        "AssetDir_Root" | "ProjDir_Root" => {
            state.focus_panel = if other == "AssetDir_Root" { FocusPanel::Assets } else { FocusPanel::Project };
            state.selected_asset = None;
            let root = state.assets_root.clone();
            state.open_folder(root);
            return;
        }
        "Fav_Models" | "Fav_Textures" | "Fav_Scenes" | "Fav_Materials" | "Fav_Scripts" | "Fav_Audio" | "Fav_Fonts" => {
            state.focus_panel = FocusPanel::Project;
            state.project_favorite = Some(match other {
                "Fav_Models" => AssetFavorite::AllModels,
                "Fav_Textures" => AssetFavorite::AllTextures,
                "Fav_Scenes" => AssetFavorite::AllScenes,
                "Fav_Materials" => AssetFavorite::AllMaterials,
                "Fav_Audio" => AssetFavorite::AllAudio,
                "Fav_Fonts" => AssetFavorite::AllFonts,
                _ => AssetFavorite::AllScripts,
            });
            state.reset_project_scroll();
            state.selected_asset = None;
            return;
        }
        "ProjZoomList" | "ProjZoomGrid" => {
            state.project_zoom = if other == "ProjZoomList" { ZOOM_MIN } else { 96.0 };
            crate::project_panel::split::save_view(state);
            return;
        }
        name if name.starts_with("Agent") && crate::agent_panel::action(state, name) => return,
        "AgentModelSettings" if !state.agent_busy() => {
            crate::external_project_ui::command(crate::external_project_ui::PREFERENCES, state, app);
            crate::external_project_ui::command("PrefCopilot", state, app);
            return;
        }
        name if name.starts_with("Agent") && crate::code_editor::assistant::context_action(state, app, name) => return,
        name if name.starts_with("Agent") && crate::code_editor::assistant::action(state, name) => return,
        "AgentNewChatBtn" | "AgentPanelNewChatBtn" => {
            state.open_agent_session(None);
            return;
        }
        "AgentHistoryBtn" | "AgentPanelHistoryBtn" => { state.toggle_chat_drawer(); return; }
        "AgentToggleSave" => { state.toggle_chat_history(); return; }
        "AgentClearChats" => {
            if state.agent.show_sessions_drawer && !state.agent_busy() && state.agent.ui.pending_erase.is_none() {
                state.agent.ui.pending_erase = Some(crate::state::ChatErase::Conversations);
            }
            return;
        }
        "AgentStopSavingConfirm" => { state.confirm_stop_chat_saving(); return; }
        "AgentClearConfirm" => { state.clear_chat_history(); return; }
        "AgentClearCancel" => { state.agent.ui.pending_erase = None; return; }
        "AgentAttachBtn" => {
            if !state.agent_busy() { state.agent.orchestrator.sessions.active_mut().attach(ContextAttachment::ActiveScene); }
            return;
        }
        "AgentSendBtn" => {
            state.send_agent_draft(app, renderer);
            return;
        }
        "AgentStopBtn" => { state.cancel_agent("Stopped. Completed scene edits remain in scene Undo history."); return; }
        "AgentOlderTurns" => { state.agent.ui.history_page = state.agent.ui.history_page.saturating_add(1); return; }
        "AgentNewerTurns" => { state.agent.ui.history_page = state.agent.ui.history_page.saturating_sub(1); return; }
        "AgentOlderSessions" => {
            let last = state.agent.orchestrator.sessions.sessions.len().saturating_sub(1) / crate::agent_panel::SESSIONS_PER_PAGE;
            state.agent.ui.session_page = state.agent.ui.session_page.saturating_add(1).min(last);
            return;
        }
        "AgentNewerSessions" => { state.agent.ui.session_page = state.agent.ui.session_page.saturating_sub(1); return; }
        "AgentContextNext" => {
            state.agent.ui.attachment_page = (state.agent.ui.attachment_page + 1).min(state.agent.orchestrator.sessions.active().attachments.len().saturating_sub(1));
            return;
        }
        "AgentContextPrevious" => { state.agent.ui.attachment_page = state.agent.ui.attachment_page.saturating_sub(1); return; }
        _ => {}
    }

    if let Some(bits) = other.strip_prefix("EntityRow_").and_then(|s| s.parse::<u64>().ok()) {
        audio::actions::select(state, app, Some(Entity::from_bits(bits)), FocusPanel::Hierarchy);
        if dbl {
            state.focus_selected(app);
        }
    } else if let Some(bits) = other.strip_prefix("Fold_Ent_").and_then(|s| s.parse::<u64>().ok()) {
        toggle_set(&mut state.collapsed_nodes, bits);
    } else if let Some(bits) = other.strip_prefix("HierVis_").and_then(|s| s.parse::<u64>().ok()) {
        toggle_set(&mut state.hidden_entities, bits);
    } else if let Some(bits) = other.strip_prefix("HierLock_").and_then(|s| s.parse::<u64>().ok()) {
        toggle_set(&mut state.locked_entities, bits);
    } else if let Some(i) = other.strip_prefix("AssetFold_").and_then(|s| s.parse::<usize>().ok()) {
        if let Some(e) = state.asset_index.get(i) {
            toggle_dir(state, e.path.clone());
        }
    } else if let Some(i) = other.strip_prefix("AssetRow_").and_then(|s| s.parse::<usize>().ok()) {
        state.focus_panel = FocusPanel::Assets;
        if let Some(e) = state.asset_index.get(i).cloned() {
            click_asset(state, e.path, e.is_dir, dbl, app, renderer);
        }
    } else if let Some(i) = other.strip_prefix("ProjDir_").and_then(|s| s.parse::<usize>().ok()) {
        state.focus_panel = FocusPanel::Project;
        if let Some(e) = state.asset_index.get(i).filter(|e| e.is_dir).cloned() {
            // The first click opens the folder and reveals its children. Keep it
            // open on the second click; the chevron explicitly collapses it.
            click_asset(state, e.path, true, false, app, renderer);
        }
    } else if let Some(i) = other.strip_prefix("ProjItem_").and_then(|s| s.parse::<usize>().ok()) {
        state.focus_panel = FocusPanel::Project;
        if let Some(e) = state.project_item(i) {
            if audio::is_audio(&e.path) || audio::unsupported(&e.path) { click_asset(state, e.path, e.is_dir, dbl, app, renderer); }
            else if !audio::importer::guard(state, audio::importer::Deferred::Asset { path: e.path.clone(), directory: e.is_dir, double: dbl }) {
                audio::importer::inspect(state, app, &e.path);
                inspect_asset(state, e.path.clone());
                if dbl { state.open_asset(&e.path, app, renderer); }
            }
        }
    } else if other.starts_with("AgentChip_") {
        let session = state.agent.orchestrator.sessions.active();
        let last = session.attachments.len().saturating_sub(1);
        let page = state.agent.ui.attachment_page.min(last);
        if !state.agent_busy() && session.attachments.get(page).is_some_and(|item|
            crate::agent_panel::chip_action_id(&session.id, page, item) == other) {
            state.agent.orchestrator.sessions.active_mut().detach(page);
            state.agent.ui.attachment_page = page.min(last.saturating_sub(1));
        }
    } else if let Some(sid) = other.strip_prefix("SessionSwitch_") {
        state.open_agent_session(Some(sid));
    } else if let Some(id) = other.strip_prefix("AgentApprove_").and_then(|id| id.parse::<u64>().ok()) {
        state.approve_agent(id, app, renderer);
    }
}
