use super::{App, EditorState, audio};

pub(super) fn cancel_preview(state: &mut EditorState, app: &mut App) -> bool {
    if crate::legacy_animation::cancel_drag(state) { return true; }
    crate::legacy_animation::clear_preview(state);
    state.tools.tl_selected_key = None;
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
    if crate::prefab_input::finish(app, state, false) { return true; }
    if crate::controls::scene_2d_gizmo_input::cancel_transaction_previews(state, app) { return true; }
    if crate::inspector_canvas_control_actions::cancel_range_previews(state, app) { return true; }
    audio::input::cancel_drag(state, app);
    audio::importer::invalidate_preview(state, app);
    false
}
