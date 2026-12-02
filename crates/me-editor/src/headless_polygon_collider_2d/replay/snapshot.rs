use super::{App, EditorState, UiTree, View};

pub(super) const EDIT_VERTICES: &str = "P2EditVertices";
pub(super) const TOOL_PRESENT: bool = cfg!(polygon_scene_tool);

#[cfg(polygon_scene_tool)]
pub(super) fn read(state: &EditorState, app: &App, tree: &UiTree, cursor: [f32; 2]) -> View {
    use super::{Handle, workspace};
    use crate::polygon_vertices::{HandleId, inspector_status, snapshot};
    let Some(entity) = state.selected else { return View::default(); };
    let Some(status) = inspector_status(state, app, entity) else { return View::default(); };
    let inspector_text = tree.iter().filter_map(|(_, node)| {
        if !node.name.starts_with("P2PolygonStatus::") { return None; }
        match &node.kind { me_ui::WidgetKind::Label { text, .. } => Some(text.clone()), _ => None }
    }).collect();
    let mut view = View { active: status.active, selected: status.selected, error: status.error, text: status.messages, inspector_text, ..Default::default() };
    let Some(scene) = workspace::find_rect(tree, "scene_view").and_then(|viewport| snapshot(state, app, viewport)) else { return view; };
    let handle = |id| match id { HandleId::Vertex(index) => Handle::Vertex(index), HandleId::Midpoint(index) => Handle::Midpoint(index) };
    view.hit = scene.hit_test(cursor).map(handle);
    view.captured = scene.dragging;
    view.hovered = scene.hovered.map(handle);
    view.selected = scene.selected;
    view.projected = scene.handles.into_iter().map(|item| (handle(item.id), item.screen)).collect();
    view.screen_outline = scene.screen_vertices;
    view.rejected_outline = scene.rejected.map(|rejected| rejected.vertices);
    view.draft = scene.dragging.then_some(scene.vertices);
    view.degenerate = scene.mapping_degenerate;
    view
}

#[cfg(not(polygon_scene_tool))]
pub(super) fn read(_: &EditorState, _: &App, _: &UiTree, _: [f32; 2]) -> View { View::default() }
