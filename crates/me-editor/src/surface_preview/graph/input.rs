use super::*;
use crate::{controls_ctx::{hover_name, region_at}, keyboard::EditorKeyInput};
use winit::{event::{ElementState, MouseButton, MouseScrollDelta}, keyboard::{KeyCode, ModifiersState}};

const DRAG_THRESHOLD: f32 = 3.0;
const COORD_LIMIT: f32 = 100_000.0;
const NUMBER_LIMIT: usize = 64;

fn canvas(tree: &UiTree) -> Option<UiRect> {
    crate::workspace::find_rect(tree, "GraphCanvas").filter(|r| r.width > 0.0 && r.height > 0.0)
}

fn inside_canvas(tree: &UiTree, [x, y]: [f32; 2]) -> bool {
    canvas(tree).is_some_and(|r| r.contains(x, y)) && region_at(tree, x, y, &["GraphCanvas"]).is_some()
}

fn inside_window(tree: &UiTree, [x, y]: [f32; 2]) -> bool {
    tree.root().and_then(|root| tree.get(root)).is_some_and(|node| node.computed_rect.contains(x, y))
}

fn node_id(name: &str, prefix: &str) -> Option<u32> { name.strip_prefix(prefix)?.parse::<u32>().ok().filter(|&id| id != 0) }
fn node_choice(name: &str, prefix: &str) -> Option<usize> { name.strip_prefix(prefix)?.parse().ok() }
fn value_axis(name: &str) -> Option<usize> { name.strip_prefix("GraphValue_")?.parse().ok() }

fn socket(doc: &Document, name: &str) -> Option<(u32, u8)> {
    let (id, port) = name.strip_prefix("GraphIn_")?.split_once('_')?;
    let (id, port): (u32, u8) = (id.parse().ok()?, port.parse().ok()?);
    let node = doc.graph.nodes.iter().find(|node| node.id == id)?;
    doc.node_inputs(node).get(usize::from(port)).map(|_| (id, port))
}

fn is_color(doc: &Document) -> bool {
    matches!(doc.selected_kind(), Some(Kind::Color(_)))
}

pub(super) fn commit_number(doc: &mut Document) -> bool {
    let Some(number) = &doc.number else { return true };
    let axis = number.axis;
    let Some(old) = doc.value(axis) else { return false };
    let color = is_color(doc);
    let Ok(value) = number.text.trim().parse::<f32>() else {
        doc.notice = "Enter a finite number.".into();
        return false;
    };
    if doc.selected_kind() == Some(Kind::Time) && value < 0.0 {
        doc.notice = "Preview time starts at zero.".into();
        return false;
    }
    if !value.is_finite() || color && !(0.0..=1.0).contains(&value) {
        doc.notice = if color { "Enter a color value from 0 to 1." } else { "Enter a finite number." }.into();
        return false;
    }
    doc.number = None;
    if value != old {
        let before = doc.graph.clone();
        doc.set_value(axis, value);
        doc.changed(before);
    }
    true
}

pub(super) fn add(doc: &mut Document, kind: Kind, canvas: UiRect) {
    if doc.graph.nodes.len() >= MAX_NODES {
        doc.fail(format!("This graph supports up to {MAX_NODES} nodes."));
        return;
    }
    let max = doc.graph.nodes.iter().map(|node| node.id).max().unwrap_or(0);
    let Some(id) = max.checked_add(1).or_else(|| (1..=MAX_NODES as u32).find(|id| !doc.graph.nodes.iter().any(|node| node.id == *id))) else { return };
    let offset = (doc.graph.nodes.len() % 6) as f32 * 12.0;
    let at = [
        ((canvas.width * 0.5 - doc.pan[0]) / doc.zoom - 72.0 + offset).clamp(-COORD_LIMIT, COORD_LIMIT),
        ((canvas.height * 0.5 - doc.pan[1]) / doc.zoom - 36.0 + offset).clamp(-COORD_LIMIT, COORD_LIMIT),
    ];
    let before = doc.graph.clone();
    doc.graph.nodes.push(Node { id, at, kind });
    doc.select(Some(id));
    doc.changed(before);
}

fn delete(doc: &mut Document) {
    let Some(id) = doc.selection else { return };
    if doc.graph.nodes.iter().find(|n| n.id == id).is_none_or(|n| !doc.can_delete_node(n)) { return; }
    let before = doc.graph.clone();
    doc.graph.nodes.retain(|node| node.id != id);
    doc.graph.links.retain(|link| link.from != id && link.to != id);
    doc.select(None);
    doc.changed(before);
}

fn toggle_output(doc: &mut Document) {
    if doc.is_subgraph() { return; }
    let Some(output) = doc.graph.nodes.iter().find(|node| node.kind.output().is_none()).cloned() else { return };
    doc.select(Some(output.id));
    if output.kind == Kind::Pbr && doc.graph.links.iter().any(|link| link.to == output.id && link.input != 0) {
        doc.notice = "Disconnect the extra PBR inputs before switching to Tint.".into();
        return;
    }
    let kind = if output.kind == Kind::Pbr { Kind::Tint } else { Kind::Pbr };
    change_kind(doc, kind);
}

fn change_kind(doc: &mut Document, kind: Kind) {
    let before = doc.graph.clone();
    if let Some(node) = doc.graph.nodes.iter_mut().find(|node| Some(node.id) == doc.selection) {
        node.kind = kind;
        doc.changed(before);
    }
}

pub(crate) fn pointer(tree: &UiTree, point: [f32; 2], button: MouseButton, event: ElementState, state: &mut EditorState) {
    let inside = inside_window(tree, point);
    let name = if inside { hover_name(tree, point[0], point[1]) } else { String::new() };
    let edit = editable(state);
    let doc = state.surface_preview.graph.as_mut().unwrap();
    if event == ElementState::Released {
        if doc.drag.is_none() { return; }
        if edit { release(doc, tree, point, &name, button); } else { doc.cancel(); }
        return;
    }
    if doc.confirm.is_some() {
        if button == MouseButton::Left && matches!(name.as_str(), "GraphCancel" | "GraphDiscard" | "GraphSaveChanges") { action(state, &name); }
        return;
    }
    if button == MouseButton::Left && matches!(name.as_str(), "GraphClose" | "GraphReload" | "GraphQuit" | "GraphMin" | "GraphMax" | "GraphTitle") {
        if doc.drag.is_some() { doc.cancel(); }
        action(state, &name);
        return;
    }
    if matches!(name.as_str(), "GraphPreviewUv" | "GraphPreviewLit" | "GraphPreviewPlay") {
        if doc.drag.is_none() && button == MouseButton::Left {
            if name == "GraphPreviewPlay" {
                if edit && doc.animated() && doc.number.is_none() {
                    doc.playing_since = doc.playing_since.is_none().then(Instant::now);
                }
            } else {
                doc.set_mode(if name == "GraphPreviewUv" { PreviewMode::Uv } else { PreviewMode::Lit });
            }
        }
        return;
    }
    if !edit || !inside { doc.cancel(); return; }
    if doc.drag.is_some() || !matches!(button, MouseButton::Left | MouseButton::Middle | MouseButton::Right) { return; }
    if button == MouseButton::Left && let Some(axis) = value_axis(&name) && doc.number.as_ref().is_some_and(|number| number.axis == axis) {
        doc.number.as_mut().unwrap().replace = true;
        return;
    }
    if !commit_number(doc) { return; }
    if button == MouseButton::Left && ext_input::handle_click(doc, &name, canvas(tree)) { return; }
    if !ext_input::commit_text(doc) { return; }
    if button == MouseButton::Left {
        match name.as_str() {
            "GraphSave" => { action(state, &name); return; }
            "GraphUndo" => { doc.undo(); return; }
            "GraphRedo" => { doc.redo(); return; }
            "GraphDelete" => { delete(doc); return; }
            "GraphOutput" => { toggle_output(doc); return; }
            "GraphFit" => { if let Some(canvas) = canvas(tree) { view::fit(doc, canvas); } return; }
            _ => {}
        }
        if !doc.is_subgraph() && render_state_ui::handle_click(doc, &name) { return; }
        if let Some(index) = node_choice(&name, "GraphSlot_") && let Some(&slot) = SLOTS.get(index)
            && matches!(doc.selected_kind(), Some(Kind::Sample(_))) {
            change_kind(doc, Kind::Sample(slot));
            return;
        }
        if let Some(index) = node_choice(&name, "GraphChannel_") && let Some(&channel) = CHANNELS.get(index)
            && matches!(doc.selected_kind(), Some(Kind::Channel(_))) {
            change_kind(doc, Kind::Channel(channel));
            return;
        }
        if let Some(index) = node_choice(&name, "GraphAdd_") && let Some(canvas) = canvas(tree) {
            if let Some(kind) = ADD.get(index) {
                add(doc, kind.clone(), canvas);
                return;
            }
            if index == ADD_CUSTOM_INDEX {
                add(doc, Kind::Custom(me_asset::surface_shader::graph::CustomFunctionSpec::default_preset()), canvas);
                return;
            }
            if index == ADD_SUBGRAPH_INDEX {
                let kind = ext_input::make_subgraph_node_kind(doc);
                add(doc, kind, canvas);
                return;
            }
        }
        if let Some(axis) = value_axis(&name) && let Some(initial) = doc.value(axis) {
            if doc.selected_kind() == Some(Kind::Time) { doc.playing_since = None; }
            doc.drag = Some(Drag::Value { axis, initial, start: point[0] });
            return;
        }
    }
    if !inside_canvas(tree, point) { return; }
    if button == MouseButton::Middle || button == MouseButton::Left && name == "GraphCanvas" {
        if button == MouseButton::Left { doc.select(None); }
        doc.drag = Some(Drag::Pan { origin: doc.pan, start: point });
    } else if button == MouseButton::Right {
        if let Some((id, port)) = socket(doc, &name) && doc.graph.links.iter().any(|link| link.to == id && link.input == port) {
            let before = doc.graph.clone();
            doc.graph.links.retain(|link| link.to != id || link.input != port);
            doc.changed(before);
        }
    } else if let Some(id) = node_id(&name, "GraphOut_") && doc.graph.nodes.iter().any(|node| node.id == id && doc.node_output(node).is_some()) {
        doc.drag = Some(Drag::Wire { from: id, cursor: point });
    } else if let Some(id) = node_id(&name, "GraphNode_") && let Some(origin) = doc.graph.nodes.iter().find(|node| node.id == id).map(|node| node.at) {
        doc.select(Some(id));
        doc.drag = Some(Drag::Move { id, origin, start: point });
    }
}

fn update_drag(doc: &mut Document, point: [f32; 2]) {
    match doc.drag {
        Some(Drag::Wire { from, .. }) => doc.drag = Some(Drag::Wire { from, cursor: point }),
        Some(Drag::Move { id, origin, start }) => {
            let [dx, dy] = [point[0] - start[0], point[1] - start[1]];
            if let Some(node) = doc.graph.nodes.iter_mut().find(|node| node.id == id) {
                node.at = if dx.hypot(dy) < DRAG_THRESHOLD { origin } else {
                    [(origin[0] + dx / doc.zoom).clamp(-COORD_LIMIT, COORD_LIMIT), (origin[1] + dy / doc.zoom).clamp(-COORD_LIMIT, COORD_LIMIT)]
                };
            }
        }
        Some(Drag::Pan { origin, start }) => doc.pan = [origin[0] + point[0] - start[0], origin[1] + point[1] - start[1]],
        Some(Drag::Value { axis, initial, start }) => {
            let dx = point[0] - start;
            let mut value = if dx.abs() < DRAG_THRESHOLD { initial } else { initial + dx * 0.01 };
            if is_color(doc) { value = value.clamp(0.0, 1.0); }
            if value.is_finite() { doc.set_value(axis, value); }
        }
        None => {}
    }
}

fn release(doc: &mut Document, tree: &UiTree, point: [f32; 2], name: &str, button: MouseButton) {
    let Some(drag) = doc.drag else { return };
    if button != MouseButton::Left && !(button == MouseButton::Middle && matches!(drag, Drag::Pan { .. })) { return; }
    let inside = if matches!(drag, Drag::Value { .. }) { inside_window(tree, point) } else { inside_canvas(tree, point) };
    if !inside { doc.cancel(); return; }
    update_drag(doc, point);
    doc.drag = None;
    match drag {
        Drag::Wire { from, .. } => {
            let Some((to, input)) = socket(doc, name) else { return };
            let before = doc.graph.clone();
            match doc.connect(Link { from, to, input }) {
                Ok(true) => doc.changed(before),
                Ok(false) => {}
                Err(error) => doc.fail(error),
            }
        }
        Drag::Move { id, origin, .. } => {
            if let Some(index) = doc.graph.nodes.iter().position(|node| node.id == id && node.at != origin) {
                let mut before = doc.graph.clone();
                before.nodes[index].at = origin;
                doc.changed(before);
            }
        }
        Drag::Value { axis, initial, start } => {
            let Some(value) = doc.value(axis) else { return };
            if (point[0] - start).abs() < DRAG_THRESHOLD && value_axis(name) == Some(axis) {
                doc.number = Some(Number { axis, text: value.to_string(), replace: true });
            } else if value != initial {
                doc.set_value(axis, initial);
                let before = doc.graph.clone();
                doc.set_value(axis, value);
                doc.changed(before);
            }
        }
        Drag::Pan { .. } => {}
    }
}

pub(crate) fn motion(tree: Option<&UiTree>, point: [f32; 2], state: &mut EditorState) {
    let edit = editable(state);
    let doc = state.surface_preview.graph.as_mut().unwrap();
    let Some(drag) = doc.drag else { return };
    let inside = tree.is_some_and(|tree| if matches!(drag, Drag::Value { .. }) { inside_window(tree, point) } else { inside_canvas(tree, point) });
    if edit && inside && doc.confirm.is_none() { update_drag(doc, point); } else { doc.cancel(); }
}

pub(crate) fn wheel(delta: MouseScrollDelta, tree: Option<&UiTree>, point: [f32; 2], state: &mut EditorState) {
    if !editable(state) { return; }
    let Some(canvas) = tree.filter(|tree| inside_canvas(tree, point)).and_then(canvas) else { return };
    let doc = state.surface_preview.graph.as_mut().unwrap();
    if doc.drag.is_some() || doc.confirm.is_some() { return; }
    let delta = match delta { MouseScrollDelta::LineDelta(_, y) => y, MouseScrollDelta::PixelDelta(p) => p.y as f32 / 120.0 };
    if !delta.is_finite() || delta == 0.0 { return; }
    let zoom = (doc.zoom * 1.12_f32.powf(delta.clamp(-8.0, 8.0))).clamp(0.5, 1.75);
    let ratio = zoom / doc.zoom;
    let [x, y] = [point[0] - canvas.x, point[1] - canvas.y];
    doc.pan = [x - (x - doc.pan[0]) * ratio, y - (y - doc.pan[1]) * ratio];
    doc.zoom = zoom;
}

pub(crate) fn key(input: EditorKeyInput<'_>, mods: ModifiersState, state: &mut EditorState) {
    if !input.pressed { return; }
    let edit = editable(state);
    let doc = state.surface_preview.graph.as_mut().unwrap();
    let code = input.code;
    if code == Some(KeyCode::Escape) {
        if input.repeat { return; }
        if doc.confirm.is_some() { action(state, "GraphCancel"); } else { doc.cancel(); }
        return;
    }
    if !edit || doc.confirm.is_some() { return; }
    let shortcut = (mods.control_key() || mods.super_key()) && !mods.alt_key();
    if shortcut && let Some(number) = doc.number.as_mut() {
        match code {
            Some(KeyCode::KeyA) => { number.replace = true; return; }
            Some(KeyCode::KeyV) => {
                if !input.repeat {
                    let pasted = crate::inspector_panel::script_console::paste_text().unwrap_or_else(|| state.clipboard_text.clone());
                    text(state, &pasted);
                }
                return;
            }
            _ => {}
        }
    }
    let action_name = match code {
        Some(KeyCode::KeyS) if shortcut && !mods.shift_key() => "GraphSave",
        Some(KeyCode::KeyZ) if shortcut && mods.shift_key() => "GraphRedo",
        Some(KeyCode::KeyZ) if shortcut => "GraphUndo",
        Some(KeyCode::KeyY) if shortcut && !mods.shift_key() => "GraphRedo",
        _ => "",
    };
    if !action_name.is_empty() {
        if input.repeat || doc.drag.is_some() || !commit_number(doc) || !ext_input::commit_text(doc) { return; }
        match action_name {
            "GraphSave" => action(state, action_name),
            "GraphUndo" => doc.undo(),
            "GraphRedo" => doc.redo(),
            _ => {}
        }
        return;
    }
    if doc.drag.is_some() { return; }
    if ext_input::handle_key(doc, input, mods, &state.clipboard_text) { return; }
    if mods.control_key() || mods.alt_key() || mods.super_key() { return; }
    if let Some(number) = doc.number.as_mut() {
        match code {
            Some(KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Tab) => { commit_number(doc); }
            Some(KeyCode::Backspace | KeyCode::Delete) if std::mem::take(&mut number.replace) => number.text.clear(),
            Some(KeyCode::Backspace) => { number.text.pop(); }
            Some(KeyCode::Delete) => {}
            _ => if let Some(chars) = input.text { text(state, chars); },
        }
    } else if !input.repeat && matches!(code, Some(KeyCode::Delete | KeyCode::KeyF)) {
        if code == Some(KeyCode::Delete) { delete(doc); } else { action(state, "GraphFit"); }
    }
}

pub(crate) fn text(state: &mut EditorState, text: &str) {
    if !editable(state) || text.is_empty() { return; }
    let doc = state.surface_preview.graph.as_mut().unwrap();
    if doc.confirm.is_some() { return; }
    if ext_input::insert_text(doc, text) { return; }
    if text.chars().any(char::is_control) { return; }
    let Some(number) = doc.number.as_mut() else { return };
    let previous = if number.replace { 0 } else { number.text.len() };
    if text.len() > NUMBER_LIMIT.saturating_sub(previous) {
        doc.notice = format!("Use up to {NUMBER_LIMIT} bytes.");
        return;
    }
    if std::mem::take(&mut number.replace) { number.text.clear(); }
    number.text.push_str(text);
}

#[cfg(test)]
mod tests {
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
}
