//! Scene actions name either the selected object or the object under the pointer.
//! Never fall back to the former when the latter disappears.
use super::{App, EditorState, Entity};
use crate::{inspector_panel::prefab::prefab_ops, state::{ActiveModal, FocusPanel, OpenMenu}};

impl EditorState {
    pub(crate) fn scene_pickable(&self, entity: Entity) -> bool {
        !self.hidden_entities.contains(&entity.to_bits()) && !self.locked_entities.contains(&entity.to_bits())
    }

    pub(crate) fn scene_hit_target(&self, app: &App, edit: bool) -> Option<Entity> {
        let (entity, _) = self.scene_ctx_hit?;
        if self.open_menu != OpenMenu::SceneContext || self.active_modal != ActiveModal::None
            || self.tools.frame_dbg.frozen(0) || !self.scene_pickable(entity)
            || !Self::is_entity_active(app, entity) || app.world.get::<me_scene::TransientSceneEntity>(entity).is_some()
        {
            return None;
        }
        let rendered = if self.scene_is_2d {
            app.world.get::<me_scene::RectTransform>(entity).is_some()
                || app.world.get::<me_render::SpriteRenderer>(entity).is_some_and(|sprite| sprite.enabled)
        } else {
            app.world.get::<me_render::MeshRenderer>(entity).is_some_and(|mesh| mesh.enabled && mesh.mesh_id != u32::MAX)
        };
        if !rendered || edit && (self.multi_selected() || self.is_playing || self.is_paused || self.code.debugger.paused.is_some()
            || prefab_ops::child_locked(app, entity)) { return None; }
        Some(entity)
    }

    pub(crate) fn scene_hit_command(&mut self, app: &mut App, name: &str) {
        let edit = name != "SceneCtx_SelectHit";
        let Some(entity) = self.scene_hit_target(app, edit) else { return };
        crate::state::audio::actions::select(self, app, Some(entity), FocusPanel::Scene);
        // A pending inspector edit may defer selection. Do not queue a destructive
        // command for later or execute it against the previous selection.
        if !edit || self.selected != Some(entity) || self.active_modal != ActiveModal::None || self.audio.deferred.is_some() { return; }
        match name {
            "SceneCtx_DuplicateHit" | "HierDupBtn" => self.duplicate_selected(app),
            "SceneCtx_DeleteHit" | "HierDelBtn" => self.delete_selected(app),
            _ => {}
        }
    }
}
