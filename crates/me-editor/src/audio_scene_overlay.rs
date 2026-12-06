//! Audio overlays for the editor Scene viewport.

use crate::{state::EditorState, theme_ext::pk};
use me_app::App;
use me_ui::{UiNodeId, UiStyle, UiTree, WidgetKind};

#[path = "audio_scene_gizmos.rs"]
pub(crate) mod gizmos;

pub(crate) fn draw(tree: &mut UiTree, parent: UiNodeId, app: &App, state: &EditorState, [width, height]: [f32; 2]) {
    gizmos::draw(tree, parent, app, state, [width, height]);
    if let Some(color) = drop_color(state, "scene_view") {
        let outline = tree.spawn("scene_view::audio_drop", WidgetKind::Panel, UiStyle {
            absolute_pos: Some([1.0, 1.0]), width: Some((width - 2.0).max(0.0)), height: Some((height - 2.0).max(0.0)),
            border_color: color, border_width: 2.0, corner_radius: 0.0, overlay: true, ..Default::default()
        });
        tree.add_child(parent, outline);
    }
}

pub(crate) fn drop_color(state: &EditorState, id: &str) -> Option<[f32; 4]> {
    state.audio.drop_feedback.as_ref().filter(|(target, _)| target == id).map(|(_, valid)| if *valid { pk::OK } else { pk::ERR })
}
