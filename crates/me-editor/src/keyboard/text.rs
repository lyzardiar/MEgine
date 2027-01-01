use crate::inspector_actions::{commit_inspector_name, commit_inspector_number};
use crate::panels::hierarchy_search;
use crate::state::{ActiveModal, EditorState, FocusedInput};
use me_app::App;

pub fn push_text(state: &mut EditorState, s: &str) {
    if crate::surface_preview::graph::active(state) { crate::surface_preview::graph::input::text(state, s); return; }
    if crate::state::snap_step::text(state, s) { return; }
    if crate::player_build::windows::text(state, s) { return; }
    if state.active_modal == ActiveModal::LayoutProfiles { crate::state::game_layout::profiles::insert(state, s); return; }
    if state.active_modal == ActiveModal::QuickSearch { crate::quick_search::insert(state, s); return; }
    if state.active_modal == ActiveModal::SceneOpen { crate::scene_document::open_recent::insert(state, s); return; }
    if state.active_modal == ActiveModal::SceneSaveAs { crate::scene_document::save_as::insert(state, s); return; }
    if state.active_modal == ActiveModal::AssetTransfer { crate::asset_db::transfer::insert(state, s); return; }
    if crate::modal_windows::blocks_workspace(state) { return; }
    if crate::state::tag_layers::insert(state, s) { return; }
    if crate::state::player_settings::insert(state, s) { return; }
    if crate::inspector_panel::data_asset::text(state, s) || crate::physics_material_2d::asset::text(state, s) { return; }
    if crate::component_search::text(state, s) || crate::name_edit::insert(state, s) { return; }
    if crate::external_project_ui::text(state, s) { return; }
    if crate::inspector_2d::sprite_browser::insert(state, s) { return; }
    if crate::inspector_2d::adaptive::text(state, s) { return; }
    if crate::inspector_virtual_list::input::insert_template_text(state, s) { return; }
    if crate::localization_actions::insert_text(state, s) { return; }
    if crate::state::input_actions_editor::text(state, s) { return; }
    if crate::inspector_panel::nested_asset::insert_text(state, s) { return; }
    if crate::inspector_panel::trail::insert_text(state, s) { return; }
    if crate::inspector_panel::line_renderer_2d::insert_text(state, s) { return; }
    if crate::inspector_lod_group::text(state, s) { return; }
    if crate::inspector_image_fill::gradient::insert_text(state, s) { return; }
    if crate::inspector_graphic_effects::insert_text(state, s) { return; }
    if crate::inspector_font_ui::text(state, s) { return; }
    if crate::state::audio::input::text_input(state, s) || crate::inspector_2d::inspector_sprite_shape_2d::sprites::picker_text(state, s) || crate::sprite_importer::normal_map::picker_text(state, s) || crate::rule_tile_actions::text(state, s) || crate::tile_palette::text(state, s) || crate::inspector_image_fill_actions::insert_text(state, s) { return; }
    if crate::inspector_2d::text_edit::insert(state, s) { return; }
    match state.focused_input {
        FocusedInput::InspectorScript => crate::inspector_panel::script_actions::input_text(state, s),
        FocusedInput::InspectorSearch => {
            let tab = state.inspector_pro.active_tab.clone();
            let q = state.inspector_pro.search_query_mut(&tab);
            q.extend(s.chars().filter(|ch| !ch.is_control()));
            state.inspector_pro.bump_cache();
        }
        FocusedInput::CameraStackSearch => { crate::inspector_camera_stack_2d::text(state, s); }
        FocusedInput::RenderTextureSearch => { crate::render_texture_actions::text(state, s); }
        FocusedInput::CameraFollowTargetSearch => { crate::inspector_camera_follow_2d::picker::text(state, s); }
        FocusedInput::ScriptMenuSearch => crate::inspector_panel::script_input::update_search(state, s),
        FocusedInput::PhysicsMaterialSearch => crate::physics_2d::material::picker::text(state, s),
        FocusedInput::PhysicsBodySearch => crate::physics_2d::connected_search_text(state, s),
        FocusedInput::CodeEditor => crate::code_editor::insert(state, s),
        FocusedInput::AgentPrompt => crate::code_editor::assistant::insert_prompt(state, s),
        FocusedInput::HierarchySearch => { state.hierarchy_search.push_str(s); hierarchy_search::reset_scroll(state); }
        FocusedInput::HierarchyRename | FocusedInput::ProjectRename | FocusedInput::InspectorName | FocusedInput::InspectorNumber => {}
        FocusedInput::InspectorCanvas => {
            if std::mem::take(&mut state.canvas_replace_draft) { state.numeric_draft.clear(); }
            state.numeric_draft.push_str(s);
        }
        FocusedInput::AssetSearch => state.asset_search.push_str(s),
        FocusedInput::ProjectSearch => { state.project_search.push_str(s); state.reset_project_scroll(); }
        FocusedInput::ConsolePath => state.console_io.path.extend(s.chars().filter(|ch| !ch.is_control())),
        FocusedInput::GitCommitMessage => {
            for ch in s.chars().filter(|ch| !ch.is_control()) {
                if state.git_vcs.commit_message.len() + ch.len_utf8() > crate::git_vcs::MAX_COMMIT_MSG_BYTES {
                    break;
                }
                state.git_vcs.commit_message.push(ch);
            }
        }
        FocusedInput::ConsoleSearch => {
            state.console_search.extend(s.chars().filter(|ch| !ch.is_control()));
            crate::console_panel::reset_scroll(state);
        }
        FocusedInput::FrameDebugSearch => state.tools.frame_dbg.insert_search(s),
        FocusedInput::FrameDebugGraphSearch => state.tools.frame_dbg.graph.insert_search(s),
        FocusedInput::ProfRemoteAddr => crate::tool_state::remote_profiler_client::addr_insert(state, s),
        FocusedInput::None | FocusedInput::TilePaletteSearch | FocusedInput::TileCreateName | FocusedInput::RuleTileCreateName | FocusedInput::RuleTileMatchGroup | FocusedInput::RuleTileConditionGroup => {}
    }
}

pub(crate) fn handle_ime_commit(state: &mut EditorState, text: &str) {
    if state.game_captured() {
        state.game_input.platform.ime.committed.push_str(text);
    } else {
        state.ime_preedit.clear();
        push_text(state, text);
    }
}

fn commit_project_rename(state: &mut EditorState, app: &mut App) {
    state.commit_asset_rename_with_history(app);
}

pub(crate) fn finish_text_focus(state: &mut EditorState, app: &mut App) {
    crate::agent_panel::approval_keys::clear(state);
    if crate::name_edit::id(state.focused_input).is_some() {
        if crate::name_edit::unchanged(state) {
            crate::name_edit::cancel(state);
        } else {
            match state.focused_input {
                FocusedInput::HierarchyRename => state.commit_rename(app),
                FocusedInput::ProjectRename => commit_project_rename(state, app),
                FocusedInput::InspectorName => commit_inspector_name(state, app),
                _ => unreachable!(),
            }
            crate::name_edit::clear(state);
        }
        return;
    }
    crate::name_edit::blur_number(state);
    if state.focused_input == FocusedInput::InspectorNumber && state.numeric_field.as_deref().is_some_and(crate::lighting_panel::probe::is_field) {
        commit_inspector_number(state, app);
        crate::lighting_panel::probe::clear_field(state);
        return;
    }
    if crate::inspector_2d::text_edit::finish(state, app) { return; }
    crate::nav_actions::link::input::finish_draft(state, app, false, false);
    if crate::inspector_2d::adaptive::finish_text(state, app, false) { return; }
    if crate::nav_actions::finish_field(state, app, true) { return; }
    if crate::animator_override_layers::cancel_draft(state) || crate::animator_override_preview::cancel_draft(state) { return; }
    if crate::localization_actions::finish_field(state, app) { return; }
    if crate::canvas_layout_actions::aspect::cancel_ratio(state) { return; }
    if crate::inspector_canvas_control_actions::cancel_softness_draft(state) { return; }
    if crate::inspector_sprite_mask::cancel_number(state) { return; }
    if crate::inspector_panel::trail::finish_text(state, app) { return; }
    if crate::inspector_panel::line_renderer_2d::finish_text(state, app) { return; }
    if crate::inspector_graphic_effects::finish_text(state, app) { return; }
    if crate::inspector_image_fill_actions::finish_draft(state, app, false) { return; }
    crate::state::audio::input::finish_number(state, app, false);
    if crate::inspector_panel::tile_inspector_actions::input::commit_text(state) || crate::rule_tile_actions::commit_text(state) { return; }
    if crate::inspector_particle_2d::fields::finish(state, app, false) { return; }
    if crate::inspector_particle_3d::finish(state, app, false) { return; }
    if crate::rig_3d::finish_field(state, app, false) || crate::inspector_components::physics_3d::commit_field(state, app, false) { return; }
    if crate::physics_2d::commit_field(state, app, false) { return; }
    match state.focused_input {
        FocusedInput::InspectorNumber => commit_inspector_number(state, app),
        FocusedInput::InspectorCanvas => crate::inspector_2d_actions::commit_field(state, app),
        FocusedInput::InspectorScript => crate::inspector_panel::script_actions::commit_draft(state, app),
        FocusedInput::ProfRemoteAddr => crate::tool_state::remote_profiler_client::addr_cancel(state),
        _ => {}
    }
    let rect_scale = state.numeric_field.as_deref().and_then(crate::inspector_2d::rect_scale::axis).is_some();
    if rect_scale { state.rect_scale_draft = None; }
    if matches!(state.focused_input, FocusedInput::InspectorNumber | FocusedInput::InspectorCanvas)
        && (rect_scale || state.numeric_field.as_deref().is_some_and(crate::insp_widgets::is_transform_axis) || crate::inspector_2d::shared_order_invalid(state))
    {
        state.numeric_field = None;
        state.numeric_draft.clear();
        state.canvas_replace_draft = false;
        state.ime_preedit.clear();
    }
    state.focused_input = FocusedInput::None;
    crate::inspector_actions::clear_stale_number_draft(state);
}
