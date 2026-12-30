use super::{ActiveDrag, EditorInputController, sprite_asset};
use crate::{code_editor::assistant, controls_ctx::region_at, state::EditorState};
use me_app::App;
use me_ui::UiTree;

const PROMPT: &str = "AgentPromptInput";
const PANEL: &str = "AgentChatPanel";

impl EditorInputController {
    pub(super) fn release_chat_context(&mut self, tree: &UiTree, state: &mut EditorState, app: &mut App) -> bool {
        let (start, moved) = match &self.active_drag {
            Some(ActiveDrag::HierReparent { start, active, .. }) => (*start, *active),
            Some(ActiveDrag::SpriteAsset { start, moved, .. }) => (*start, *moved),
            _ => return false,
        };
        let [x, y] = self.cursor_px;
        let Some(hit) = region_at(tree, x, y, &[PROMPT, PANEL]) else { return false; };
        if !sprite_asset::completed_drag(state, moved, start, self.cursor_px) { return false; }
        let prompt = hit == PROMPT && !state.agent.show_sessions_drawer;
        let attach = if !prompt { false }
            else if state.is_playing {
                state.agent.ui.status = "Stop Play mode before attaching context.".into();
                false
            } else if state.agent_busy() {
                state.agent.ui.status = "Stop the current Chat request before attaching context.".into();
                false
            } else { true };
        match &self.active_drag {
            Some(ActiveDrag::HierReparent { entity, .. }) => {
                let entity = *entity;
                self.active_drag = None;
                crate::inspector_ik2d::hover_target(state, app, None, entity);
                state.camera_follow.drop_hover = false;
                crate::hierarchy_reparent::clear(state);
                if attach {
                    let selection = state.selected_entities();
                    let entities = if selection.contains(&entity) { selection.to_vec() } else { vec![entity] };
                    assistant::attach_objects(state, app, &entities);
                }
            }
            Some(ActiveDrag::SpriteAsset { source, path, folder, .. }) => {
                if attach { sprite_asset::attach_chat_script(state, path, *folder, source.as_deref()); }
                self.cancel_sprite_asset_drag(state);
                crate::inspector_2d::inspector_sprite_shape_2d::sprites::refresh_drop(state, None, self.cursor_px, None, None);
            }
            _ => unreachable!(),
        }
        true
    }
}

#[cfg(test)]
mod tests;
