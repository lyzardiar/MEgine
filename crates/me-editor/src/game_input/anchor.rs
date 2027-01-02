//! Resolve the physical UI rect for anchoring the native IME candidate window.

use crate::controls_ctx::find_named_rect;
use crate::state::{ActiveModal, EditorState, FocusedInput};
use me_ui::UiTree;

fn rect_of(tree: &UiTree, name: &str) -> Option<[f32; 4]> {
    let r = find_named_rect(tree, name)?;
    let s = tree.scale_factor;
    Some([r.x * s, r.y * s, r.width * s, r.height * s])
}

fn first_rect(tree: &UiTree, names: &[&str]) -> Option<[f32; 4]> {
    names.iter().find_map(|name| rect_of(tree, name))
}

fn number_rect(tree: &UiTree, id: &str) -> Option<[f32; 4]> {
    // Scrub, slider and versioned probe controls display the same logical field under different IDs.
    if let Some((_, caret)) = tree.iter().find(|(_, node)| node.name.strip_suffix("::caret").and_then(crate::insp_widgets::number_control) == Some(id)) {
        return rect_of(tree, &caret.name);
    }
    let inp = format!("{id}::inp");
    let draft_low = format!("{id}::draft");
    let draft_cap = format!("{id}::Draft");
    first_rect(tree, &[&inp, &draft_low, &draft_cap, id])
}

fn canvas_field_rect(tree: &UiTree, id: &str) -> Option<[f32; 4]> {
    let draft_cap = format!("{id}::Draft");
    let draft_low = format!("{id}::draft");
    let edit_draft = format!("CanvasEdit_{id}::draft");
    let edit = format!("CanvasEdit_{id}");
    let inp = format!("{id}::inp");
    first_rect(tree, &[&format!("{id}::caret"), &format!("{edit}::caret"), &draft_cap, &draft_low, &edit_draft, &edit, &inp, id])
}

pub(crate) fn editor_anchor(tree: &UiTree, state: &EditorState) -> Option<[f32; 4]> {
    if state.active_modal == ActiveModal::GameResolution {
        return None;
    }
    if state.active_modal == ActiveModal::LayoutProfiles {
        return first_rect(tree, &["LayoutProfileName::caret", "LayoutProfileName"]);
    }
    if state.active_modal == ActiveModal::QuickSearch {
        return rect_of(tree, "QuickSearchInput");
    }
    if state.active_modal == ActiveModal::SceneOpen {
        return rect_of(tree, "SceneOpenSearch");
    }
    if state.active_modal == ActiveModal::SceneSaveAs {
        return first_rect(tree, &["SceneSaveAsName::caret", "SceneSaveAsName"]);
    }
    if crate::asset_db::transfer::editing(state) { return first_rect(tree, &["TransferPath::caret", "TransferPath"]); }
    if crate::player_build::windows::editing(state) {
        return first_rect(tree, &["BuildWindowsExeName::caret", "BuildWindowsExeName"]);
    }
    if crate::state::player_settings::active(state) {
        return rect_of(tree, crate::state::player_settings::ime_owner(state)?);
    }
    if crate::state::tag_layers::active(state) {
        let slot = crate::state::tag_layers::ime_owner(state)?;
        let id = if slot == 0 { "TagManagerTag" } else { "TagManagerLayer" };
        return rect_of(tree, id);
    }
    if state.external_projects.routed() {
        return state.external_projects.ime_field().and_then(|field| rect_of(tree, field));
    }
    if let Some(anchor) = crate::color_picker::wheel::ime_anchor(tree, state) {
        let s = tree.scale_factor;
        return Some([anchor[0] * s, anchor[1] * s, anchor[2] * s, anchor[3] * s]);
    }
    if state.game_captured() {
        return None;
    }
    if crate::inspector_2d::sprite_browser::search_owner(state).is_some() {
        return first_rect(tree, &["SpriteBrowserSearch::caret", "SpriteBrowserSearch"]);
    }
    if crate::component_search::active(state.open_menu) {
        return first_rect(tree, &["AddCompSearchInput::caret", crate::component_search::INPUT]);
    }
    if crate::inspector_panel::data_asset::ime_owner(state).is_some() {
        return crate::inspector_panel::data_asset::ime_anchor(tree, state);
    }
    if let Some(field) = crate::inspector_font_ui::ime_field(state) {
        return rect_of(tree, field);
    }

    match state.focused_input {
        FocusedInput::None => state.snap_draft.is_some().then(|| rect_of(tree, "SnapStepInput")).flatten(),
        FocusedInput::CodeEditor => rect_of(tree, state.code.anchor()),
        FocusedInput::AgentPrompt => rect_of(tree, "AgentPromptInput"),
        FocusedInput::HierarchySearch => rect_of(tree, "HierarchySearchInput"),
        FocusedInput::InspectorSearch => {
            let id = crate::name_edit::search_box_id(&state.inspector_pro.active_tab);
            let caret = format!("{id}::caret");
            first_rect(tree, &[&caret, &id])
        }
        focus @ (FocusedInput::HierarchyRename | FocusedInput::ProjectRename | FocusedInput::InspectorName) => {
            let id = crate::name_edit::id(focus)?;
            first_rect(tree, &[&format!("{id}::caret"), id])
        }
        FocusedInput::InspectorNumber => state.numeric_field.as_deref().and_then(|id| number_rect(tree, id)),
        FocusedInput::InspectorCanvas => {
            if let Some(id) = crate::inspector_2d::text_edit::caret_id(state)
                && let Some(rect) = rect_of(tree, id)
            {
                return Some(rect);
            }
            if let Some(id) = state.tile_asset_draft.input.as_deref() {
                let draft = format!("{id}::draft");
                if let Some(rect) = first_rect(tree, &[&draft, id]) {
                    return Some(rect);
                }
            }
            state.numeric_field.as_deref().and_then(|id| canvas_field_rect(tree, id))
        }
        FocusedInput::InspectorScript => {
            let id = state.script_ui.draft.as_ref()?.target.id();
            let caret = format!("{id}::caret");
            first_rect(tree, &[&caret, &id])
        }
        FocusedInput::ScriptMenuSearch => rect_of(tree, "ScriptMenuSearchInput"),
        FocusedInput::CameraFollowTargetSearch => rect_of(tree, crate::inspector_camera_follow_2d::picker::SEARCH),
        FocusedInput::RenderTextureSearch => rect_of(tree, crate::render_texture_actions::SEARCH),
        FocusedInput::CameraStackSearch => rect_of(tree, crate::inspector_camera_stack_2d::SEARCH),
        FocusedInput::PhysicsBodySearch => rect_of(tree, "P2ConnectedBodySearch"),
        FocusedInput::PhysicsMaterialSearch => rect_of(tree, "P2MatPickerSearch"),
        FocusedInput::AssetSearch => rect_of(tree, "AssetSearchInput"),
        FocusedInput::ProjectSearch => rect_of(tree, "ProjectSearchInput"),
        FocusedInput::ConsoleSearch => rect_of(tree, "ConsoleSearchInput"),
        FocusedInput::ConsolePath => rect_of(tree, "ConsolePathInput"),
        FocusedInput::GitCommitMessage => rect_of(tree, crate::git_vcs_ui::COMMIT_INPUT_ID),
        FocusedInput::FrameDebugSearch => rect_of(tree, "Input_FdSearch"),
        FocusedInput::FrameDebugGraphSearch => rect_of(tree, "Input_FdRgSearch"),
        FocusedInput::ProfRemoteAddr => rect_of(tree, "ProfRemoteAddr"),
        FocusedInput::TilePaletteSearch => rect_of(tree, "TilePaletteSearch"),
        FocusedInput::TileCreateName => rect_of(tree, "TileCreateName"),
        FocusedInput::RuleTileCreateName
        | FocusedInput::RuleTileMatchGroup
        | FocusedInput::RuleTileConditionGroup => {
            let s = tree.scale_factor;
            crate::rule_tile_ui::ime_anchor(tree, state).map(|[x, y, w, h]| [x * s, y * s, w * s, h * s])
        }
    }
}
