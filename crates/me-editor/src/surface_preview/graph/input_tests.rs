use super::*;
use super::super::{tests::fixture, workspace};

fn doc(state: &EditorState) -> &Document { state.surface_preview.graph.as_ref().unwrap() }
fn layout(state: &EditorState) -> UiTree { workspace(state, 1280.0, 800.0).unwrap() }
fn rect(tree: &UiTree, name: &str) -> UiRect { crate::workspace::find_rect(tree, name).unwrap() }

fn press(state: &mut EditorState, code: KeyCode, mods: ModifiersState) {
    key(EditorKeyInput { code: Some(code), pressed: true, repeat: false, text: None }, mods, state);
}

#[test]
fn node_drag_can_cancel_and_commits_one_undo() {
    let (_stage, mut state, _) = fixture();
    let before = doc(&state).graph.clone();
    let tree = layout(&state);
    let node = rect(&tree, "GraphNode_1");
    let start = [node.x + node.width * 0.5, node.y + node.height * 0.5];
    let [dx, dy] = [34.0, 20.0];
    let end = [start[0] + dx, start[1] + dy];
    let [x, y] = before.nodes[0].at;
    assert_eq!(hover_name(&tree, start[0], start[1]), "GraphNode_1");

    pointer(&tree, start, MouseButton::Left, ElementState::Pressed, &mut state);
    motion(Some(&tree), end, &mut state);
    assert_eq!(doc(&state).graph.nodes[0].at, [x + dx, y + dy]);
    press(&mut state, KeyCode::Escape, ModifiersState::empty());
    pointer(&tree, end, MouseButton::Left, ElementState::Released, &mut state);
    assert_eq!(doc(&state).graph, before);
    assert!(doc(&state).undo.is_empty());

    pointer(&tree, start, MouseButton::Left, ElementState::Pressed, &mut state);
    motion(Some(&tree), end, &mut state);
    let tree = layout(&state);
    pointer(&tree, end, MouseButton::Left, ElementState::Released, &mut state);
    assert_eq!(doc(&state).graph.nodes[0].at, [x + dx, y + dy]);
    assert_eq!(doc(&state).undo.len(), 1);
    press(&mut state, KeyCode::KeyZ, ModifiersState::CONTROL);
    assert_eq!(doc(&state).graph, before);
    assert!(doc(&state).undo.is_empty());
}

#[test]
fn viewport_pan_zoom_and_keyboard_fit_keep_graph_history_clean() {
    let (_stage, mut state, _) = fixture();
    let before = doc(&state).graph.clone();
    let tree = layout(&state);
    let canvas = canvas(&tree).unwrap();
    let start = [canvas.x + canvas.width * 0.75, canvas.y + canvas.height * 0.75];
    let end = [start[0] + 40.0, start[1] - 24.0];
    assert_eq!(hover_name(&tree, start[0], start[1]), "GraphCanvas");
    pointer(&tree, start, MouseButton::Left, ElementState::Pressed, &mut state);
    motion(Some(&tree), end, &mut state);
    pointer(&tree, end, MouseButton::Left, ElementState::Released, &mut state);
    assert_eq!(doc(&state).pan, [40.0, -24.0]);

    let origin = [canvas.x, canvas.y];
    let world = |doc: &Document, axis: usize| (end[axis] - origin[axis] - doc.pan[axis]) / doc.zoom;
    let anchor = [world(doc(&state), 0), world(doc(&state), 1)];
    wheel(MouseScrollDelta::LineDelta(0.0, 1.0), Some(&tree), end, &mut state);
    assert!(doc(&state).zoom > 1.0);
    assert!((world(doc(&state), 0) - anchor[0]).abs() < 0.001);
    assert!((world(doc(&state), 1) - anchor[1]).abs() < 0.001);

    press(&mut state, KeyCode::KeyF, ModifiersState::empty());
    let tree = layout(&state);
    let left = rect(&tree, "GraphNode_1");
    let right = rect(&tree, "GraphNode_2");
    for node in [left, right] {
        assert!(canvas.contains(node.x, node.y));
        assert!(canvas.contains(node.x + node.width, node.y + node.height));
    }
    let top = left.y.min(right.y);
    let bottom = (left.y + left.height).max(right.y + right.height);
    assert!(((left.x + right.x + right.width) * 0.5 - (canvas.x + canvas.width * 0.5)).abs() <= 1.0);
    assert!(((top + bottom) * 0.5 - (canvas.y + canvas.height * 0.5)).abs() <= 1.0);
    assert_eq!(doc(&state).graph, before);
    assert!(doc(&state).undo.is_empty());
    assert!(!doc(&state).dirty());
}
