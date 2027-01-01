use super::{App, EditorState, audio};
use crate::tool_state::AnimatorSelection;
use me_anim::AnimatorController;

/// A motion edit does not replace its graph. Revalidate the target after a history operation
/// so a different state at the same index never inherits the motion picker.
pub(super) struct SkinSelection {
    entity: me_ecs::Entity,
    controller: String,
    index: usize,
    name: String,
}

impl SkinSelection {
    pub(super) fn capture(state: &EditorState, app: &App) -> Option<Self> {
        if state.animator2d.active.is_some() { return None; }
        let AnimatorSelection::State(index) = state.tools.anim_selected else { return None };
        let entity = state.inspected_entity()?;
        if !crate::animator_skin3d_ext::entity_controller(app, entity) { return None; }
        let ctrl = app.world.get::<AnimatorController>(entity)?;
        let name = ctrl.states.get(index)?.name.clone();
        Some(Self { entity, controller: ctrl.controller_name.clone(), index, name })
    }

    pub(super) fn restore(self, state: &mut EditorState, app: &App) {
        if state.inspected_entity() != Some(self.entity) || state.animator2d.active.is_some()
            || !crate::animator_skin3d_ext::entity_controller(app, self.entity) { return; }
        let Some(ctrl) = app.world.get::<AnimatorController>(self.entity) else { return; };
        if ctrl.controller_name == self.controller && ctrl.states.get(self.index).is_some_and(|node| node.name == self.name)
            && ctrl.states.iter().filter(|node| node.name == self.name).count() == 1 {
            state.tools.anim_selected = AnimatorSelection::State(self.index);
        }
    }
}

pub(super) fn cancel_preview(state: &mut EditorState, app: &mut App) -> bool {
    if crate::legacy_animation::cancel_drag(state) { return true; }
    crate::legacy_animation::clear_preview(state);
    crate::inspector_components::animator::graph::leave(state);
    state.tools.clear_timeline_selection();
    if state.animator2d.active.is_none() {
        state.tools.anim_selected = Default::default();
        state.tools.anim_pending_src = None;
    }
    crate::inspector_2d::adaptive::cancel(state);
    crate::inspector_particle_2d::cancel_ring_input(state);
    if crate::inspector_ik2d::cancel(state, app) | crate::scene_ik2d_overlay::finish(state, app, false) { return true; }
    crate::inspector_panel::line_renderer_2d::scene::cancel(state);
    crate::inspector_particle_3d::discard(state);
    crate::polygon_vertices::before_history(state);
    crate::inspector_camera_follow_2d::polygon::discard(state, false);
    if crate::controls::terrain_brush::cancel(&mut state.tools.terrain_brush, Some(&mut app.world)) { return true; }
    if crate::rig_3d::finish_field(state, app, true) { return true; }
    if crate::color_picker::finish_input_color_drag(app, state, false) { return true; }
    if crate::controls::scene_2d_gizmo_input::cancel_transaction_previews(state, app) { return true; }
    if crate::inspector_canvas_control_actions::cancel_range_previews(state, app) { return true; }
    audio::input::cancel_drag(state, app);
    audio::importer::invalidate_preview(state, app);
    false
}
