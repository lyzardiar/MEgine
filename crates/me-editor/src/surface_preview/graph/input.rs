use super::*;
use crate::{controls_ctx::{hover_name, region_at}, keyboard::EditorKeyInput};
use winit::{event::{ElementState, MouseButton, MouseScrollDelta}, keyboard::{KeyCode, ModifiersState}};

const DRAG_THRESHOLD: f32 = 3.0;
const COORD_LIMIT: f32 = 100_000.0;
const NUMBER_LIMIT: usize = 64;
const DOUBLE_CLICK_MS: u128 = 360;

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

pub(super) fn add_at(doc: &mut Document, kind: Kind, world_pos: [f32; 2]) -> Option<u32> {
    if doc.graph.nodes.len() >= MAX_NODES {
        doc.fail(format!("This graph supports up to {MAX_NODES} nodes."));
        return None;
    }
    let max = doc.graph.nodes.iter().map(|node| node.id).max().unwrap_or(0);
    let id = max.checked_add(1).or_else(|| (1..=MAX_NODES as u32).find(|id| !doc.graph.nodes.iter().any(|node| node.id == *id)))?;
    let snapped = layout_ops::snap_pos(world_pos, doc.snap_to_grid);
    let at = [snapped[0].clamp(-COORD_LIMIT, COORD_LIMIT), snapped[1].clamp(-COORD_LIMIT, COORD_LIMIT)];
    doc.graph.nodes.push(Node { id, at, kind });
    doc.select(Some(id));
    Some(id)
}

pub(super) fn add(doc: &mut Document, kind: Kind, canvas: UiRect) {
    let offset = (doc.graph.nodes.len() % 6) as f32 * 12.0;
    let world = [
        (canvas.width * 0.5 - doc.pan[0]) / doc.zoom - 72.0 + offset,
        (canvas.height * 0.5 - doc.pan[1]) / doc.zoom - 36.0 + offset,
    ];
    let before = doc.graph.clone();
    if add_at(doc, kind, world).is_some() {
        doc.changed(before);
    }
}

fn delete(doc: &mut Document) {
    let targets: Vec<u32> = layout_ops::selected_ids(doc)
        .into_iter()
        .filter(|id| doc.graph.nodes.iter().find(|n| n.id == *id).is_some_and(|n| doc.can_delete_node(n)))
        .collect();
    if targets.is_empty() { return; }
    let before = doc.graph.clone();
    doc.graph.nodes.retain(|node| !targets.contains(&node.id));
    doc.graph.links.retain(|link| !targets.contains(&link.from) && !targets.contains(&link.to));
    doc.select(None);
    doc.changed(before);
}

fn toggle_output(doc: &mut Document) {
    if doc.is_subgraph() { return; }
    let Some(output) = doc.graph.nodes.iter().find(|node| node.kind.is_master_output()).cloned() else { return };
    doc.select(Some(output.id));
    let has_extra = doc.graph.links.iter().any(|link| link.to == output.id && link.input != 0);
    let next = match output.kind {
        Kind::Tint => Kind::Pbr,
        Kind::Pbr => {
            if has_extra {
                doc.notice = "Disconnect the extra PBR inputs before switching to Unlit.".into();
                return;
            }
            Kind::Unlit
        }
        Kind::Unlit => {
            if has_extra {
                doc.notice = "Disconnect the extra Unlit inputs before switching to Tint.".into();
                return;
            }
            Kind::Tint
        }
        _ => return,
    };
    change_kind(doc, next);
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
    if event == ElementState::Pressed && button == MouseButton::Left {
        if name == "GraphNavBack" { navigate_back(state); return; }
        if name == "GraphSubRefOpen" {
            let rel = state.surface_preview.graph.as_ref().and_then(|d| match d.selected_kind() {
                Some(Kind::SubGraph(r)) if !r.path.is_empty() => Some(r.path),
                _ => None,
            });
            if let Some(path) = rel { open_subgraph_drilldown(state, &path); }
            return;
        }
    }
    let shift = state.canvas_pick_modifiers[0];
    pointer_with_mods(tree, point, button, event, shift, state, inside, name, edit);
}

#[cfg(test)]
pub(crate) fn pointer_with_shift(tree: &UiTree, point: [f32; 2], button: MouseButton, event: ElementState, shift: bool, state: &mut EditorState) {
    let inside = inside_window(tree, point);
    let name = if inside { hover_name(tree, point[0], point[1]) } else { String::new() };
    let edit = editable(state);
    pointer_with_mods(tree, point, button, event, shift, state, inside, name, edit);
}

#[allow(clippy::too_many_arguments)]
fn pointer_with_mods(tree: &UiTree, point: [f32; 2], button: MouseButton, event: ElementState, shift: bool, state: &mut EditorState, inside: bool, name: String, edit: bool) {
    let doc = state.surface_preview.graph.as_mut().unwrap();
    if event == ElementState::Released {
        if doc.drag.is_none() { return; }
        if edit || matches!(doc.drag, Some(Drag::OrbitPreview { .. })) {
            release(doc, tree, point, &name, button);
        } else {
            doc.cancel();
        }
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
    if button == MouseButton::Left {
        match name.as_str() {
            "GraphPreviewUv" | "GraphPreviewLit" | "GraphPreviewPlay" => {
                if doc.drag.is_none() {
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
            "GraphCh_Alb" => { doc.set_channel(PreviewChannel::Albedo); return; }
            "GraphCh_Nrm" => { doc.set_channel(PreviewChannel::Normal); return; }
            "GraphCh_Rgh" => { doc.set_channel(PreviewChannel::Roughness); return; }
            "GraphCh_Met" => { doc.set_channel(PreviewChannel::Metallic); return; }
            "GraphSh_Sph" => { doc.set_shape(PreviewShape::Sphere); return; }
            "GraphSh_Cub" => { doc.set_shape(PreviewShape::Cube); return; }
            "GraphSh_Tor" => { doc.set_shape(PreviewShape::Torus); return; }
            "GraphToggleBB" => { doc.show_blackboard = !doc.show_blackboard; return; }
            "GraphToggleWgsl" => { doc.show_wgsl = !doc.show_wgsl; return; }
            "GraphStatus" => {
                if let Some(id) = doc.diagnostic.as_ref().and_then(|d| d.node_id) {
                    doc.focus_node(id);
                }
                return;
            }
            "GraphPreviewFrame" | "GraphPreview" => {
                doc.drag = Some(Drag::OrbitPreview { origin: doc.orbit, start: point });
                return;
            }
            _ => {}
        }
    } else if matches!(name.as_str(), "GraphPreviewUv" | "GraphPreviewLit" | "GraphPreviewPlay") {
        return;
    }
    if !edit || !inside { doc.cancel(); return; }
    if doc.drag.is_some() || !matches!(button, MouseButton::Left | MouseButton::Middle | MouseButton::Right) { return; }
    if button == MouseButton::Left && search_menu::handle_click(doc, &name) { return; }
    if button == MouseButton::Left && let Some(axis) = value_axis(&name) && doc.number.as_ref().is_some_and(|number| number.axis == axis) {
        doc.number.as_mut().unwrap().replace = true;
        return;
    }
    if !commit_number(doc) { return; }
    if button == MouseButton::Left && blackboard_ui::handle_click(doc, &name, canvas(tree)) { return; }
    if button == MouseButton::Left && ext_input::handle_click(doc, &name, canvas(tree)) { return; }
    if !ext_input::commit_text(doc) { return; }
    if button == MouseButton::Left {
        match name.as_str() {
            "GraphSave" => { action(state, &name); return; }
            "GraphUndo" => { doc.undo(); return; }
            "GraphRedo" => { doc.redo(); return; }
            "GraphDelete" => { delete(doc); return; }
            "GraphOutput" => { toggle_output(doc); return; }
            "GraphSnap" => { doc.snap_to_grid = !doc.snap_to_grid; return; }
            "GraphLayout" => { layout_ops::auto_layout(doc); return; }
            "GraphGroup" => { layout_ops::group_selected(doc); return; }
            "GraphBoolToggle" => {
                let before = doc.graph.clone();
                if let Some(n) = doc.graph.nodes.iter_mut().find(|n| Some(n.id) == doc.selection)
                    && let Kind::BoolConst(b) = &mut n.kind
                {
                    *b = !*b;
                    doc.changed(before);
                }
                return;
            }
            "GraphFit" => { if let Some(canvas) = canvas(tree) { view::fit(doc, canvas); } return; }
            _ => {}
        }
        if !doc.is_subgraph() && render_state_ui::handle_click(doc, &name) { return; }
        if let Some(index) = node_choice(&name, "GraphSlot_") && let Some(&slot) = SLOTS.get(index)
            && matches!(doc.selected_kind(), Some(Kind::Sample(_))) {
            change_kind(doc, Kind::Sample(slot)); return;
        }
        if let Some(index) = node_choice(&name, "GraphChannel_") && let Some(&channel) = CHANNELS.get(index)
            && matches!(doc.selected_kind(), Some(Kind::Channel(_))) {
            change_kind(doc, Kind::Channel(channel)); return;
        }
        if let Some(index) = node_choice(&name, "GraphAdd_") && let Some(canvas) = canvas(tree) {
            if let Some(kind) = ADD.get(index) { add(doc, kind.clone(), canvas); return; }
            if index == ADD_CUSTOM_INDEX {
                add(doc, Kind::Custom(me_asset::surface_shader::graph::CustomFunctionSpec::default_preset()), canvas); return;
            }
            if index == ADD_SUBGRAPH_INDEX {
                let kind = ext_input::make_subgraph_node_kind(doc);
                add(doc, kind, canvas); return;
            }
        }
        if let Some(axis) = value_axis(&name) && let Some(initial) = doc.value(axis) {
            if doc.selected_kind() == Some(Kind::Time) { doc.playing_since = None; }
            doc.drag = Some(Drag::Value { axis, initial, start: point[0] }); return;
        }
    }
    if !inside_canvas(tree, point) { return; }
    if button == MouseButton::Middle || button == MouseButton::Left && name == "GraphCanvas" {
        if button == MouseButton::Left {
            doc.search_menu = None;
            doc.select(None);
        }
        doc.drag = Some(Drag::Pan { origin: doc.pan, start: point });
    } else if button == MouseButton::Right {
        if let Some((id, port)) = socket(doc, &name) && doc.graph.links.iter().any(|link| link.to == id && link.input == port) {
            let before = doc.graph.clone();
            doc.graph.links.retain(|link| link.to != id || link.input != port);
            doc.changed(before);
        } else if name == "GraphCanvas" && let Some(rect) = canvas(tree) {
            search_menu::open_at(doc, [point[0] - rect.x, point[1] - rect.y], None);
        }
    } else if let Some(gid) = node_id(&name, "GraphGroupHdr_") && let Some(g) = doc.graph.groups.iter().find(|g| g.id == gid) {
        let members = layout_ops::group_members(doc, g);
        doc.drag = Some(Drag::GroupMove { group_id: gid, group_origin: g.at, members, start: point });
    } else if let Some(nid) = node_id(&name, "GraphNote_") && let Some(n) = doc.graph.notes.iter().find(|n| n.id == nid) {
        doc.drag = Some(Drag::NoteMove { note_id: nid, origin: n.at, start: point });
    } else if let Some(id) = node_id(&name, "GraphOut_") && doc.graph.nodes.iter().any(|node| node.id == id && doc.node_output(node).is_some()) {
        doc.drag = Some(Drag::Wire { from: id, cursor: point });
    } else if let Some(id) = node_id(&name, "GraphNode_") && doc.graph.nodes.iter().any(|node| node.id == id) {
        // Double-click SubGraph node drills directly into its `.mgraph.ron` asset.
        let now = Instant::now();
        let is_dbl = doc.last_click.is_some_and(|(t, prev)| prev == id && now.duration_since(t).as_millis() <= DOUBLE_CLICK_MS);
        doc.last_click = Some((now, id));
        if is_dbl && !shift {
            if let Some(Kind::SubGraph(r)) = doc.graph.nodes.iter().find(|n| n.id == id).map(|n| &n.kind)
                && !r.path.is_empty()
            {
                let path = r.path.clone();
                open_subgraph_drilldown(state, &path);
                return;
            }
        }
        if shift {
            layout_ops::toggle_select(doc, id);
        } else if !layout_ops::is_selected(doc, id) {
            doc.select(Some(id));
        } else {
            doc.selection = Some(id);
        }
        let origins: Vec<(u32, [f32; 2])> = layout_ops::selected_ids(doc)
            .into_iter()
            .filter_map(|sel| doc.graph.nodes.iter().find(|n| n.id == sel).map(|n| (sel, n.at)))
            .collect();
        doc.drag = Some(Drag::Move { primary: id, origins, start: point });
    }
}

fn update_drag(doc: &mut Document, point: [f32; 2]) {
    let snap = doc.snap_to_grid;
    let zoom = doc.zoom;
    match doc.drag.clone() {
        Some(Drag::Wire { from, .. }) => doc.drag = Some(Drag::Wire { from, cursor: point }),
        Some(Drag::Move { ref origins, start, .. }) => {
            let [dx, dy] = [point[0] - start[0], point[1] - start[1]];
            let moved = dx.hypot(dy) >= DRAG_THRESHOLD;
            for &(id, origin) in origins {
                if let Some(node) = doc.graph.nodes.iter_mut().find(|n| n.id == id) {
                    node.at = if !moved { origin } else {
                        let p = layout_ops::snap_pos([origin[0] + dx / zoom, origin[1] + dy / zoom], snap);
                        [p[0].clamp(-COORD_LIMIT, COORD_LIMIT), p[1].clamp(-COORD_LIMIT, COORD_LIMIT)]
                    };
                }
            }
        }
        Some(Drag::GroupMove { group_id, group_origin, ref members, start }) => {
            let [dx, dy] = [point[0] - start[0], point[1] - start[1]];
            let moved = dx.hypot(dy) >= DRAG_THRESHOLD;
            if let Some(g) = doc.graph.groups.iter_mut().find(|g| g.id == group_id) {
                g.at = if !moved { group_origin } else { layout_ops::snap_pos([group_origin[0] + dx / zoom, group_origin[1] + dy / zoom], snap) };
            }
            for &(id, origin) in members {
                if let Some(n) = doc.graph.nodes.iter_mut().find(|n| n.id == id) {
                    n.at = if !moved { origin } else { layout_ops::snap_pos([origin[0] + dx / zoom, origin[1] + dy / zoom], snap) };
                }
            }
        }
        Some(Drag::NoteMove { note_id, origin, start }) => {
            let [dx, dy] = [point[0] - start[0], point[1] - start[1]];
            if let Some(n) = doc.graph.notes.iter_mut().find(|n| n.id == note_id) {
                n.at = if dx.hypot(dy) < DRAG_THRESHOLD { origin } else { layout_ops::snap_pos([origin[0] + dx / zoom, origin[1] + dy / zoom], snap) };
            }
        }
        Some(Drag::OrbitPreview { origin, start }) => {
            let [dx, dy] = [point[0] - start[0], point[1] - start[1]];
            doc.orbit = [origin[0] + dx * 0.015, (origin[1] + dy * 0.012).clamp(-1.2, 1.2)];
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
    let Some(drag) = doc.drag.clone() else { return };
    if button != MouseButton::Left && !(button == MouseButton::Middle && matches!(drag, Drag::Pan { .. })) { return; }
    let inside = if matches!(drag, Drag::Value { .. } | Drag::OrbitPreview { .. }) { inside_window(tree, point) } else { inside_canvas(tree, point) };
    if !inside { doc.cancel(); return; }
    update_drag(doc, point);
    doc.drag = None;
    match drag {
        Drag::Wire { from, .. } => {
            if let Some((to, input)) = socket(doc, name) {
                let before = doc.graph.clone();
                match doc.connect(Link { from, to, input }) {
                    Ok(true) => doc.changed(before),
                    Ok(false) => {}
                    Err(error) => doc.fail(error),
                }
            } else if name == "GraphCanvas" && let Some(rect) = canvas(tree) {
                // Dropping a wire onto blank canvas opens fuzzy search & auto-connects!
                search_menu::open_at(doc, [point[0] - rect.x, point[1] - rect.y], Some(from));
            }
        }
        Drag::Move { origins, .. } => {
            let any_moved = origins.iter().any(|&(id, origin)| doc.graph.nodes.iter().find(|n| n.id == id).is_some_and(|n| n.at != origin));
            if any_moved {
                let mut before = doc.graph.clone();
                for (id, origin) in origins {
                    if let Some(n) = before.nodes.iter_mut().find(|n| n.id == id) { n.at = origin; }
                }
                // Pure layout edit: records undo without triggering shader recompile!
                doc.changed_layout(before);
            }
        }
        Drag::GroupMove { group_id, group_origin, members, .. } => {
            let moved = doc.graph.groups.iter().find(|g| g.id == group_id).is_some_and(|g| g.at != group_origin);
            if moved {
                let mut before = doc.graph.clone();
                if let Some(g) = before.groups.iter_mut().find(|g| g.id == group_id) { g.at = group_origin; }
                for (id, origin) in members {
                    if let Some(n) = before.nodes.iter_mut().find(|n| n.id == id) { n.at = origin; }
                }
                doc.changed_layout(before);
            }
        }
        Drag::NoteMove { note_id, origin, .. } => {
            if let Some(idx) = doc.graph.notes.iter().position(|n| n.id == note_id && n.at != origin) {
                let mut before = doc.graph.clone();
                before.notes[idx].at = origin;
                doc.changed_layout(before);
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
        Drag::OrbitPreview { .. } | Drag::Pan { .. } => {}
    }
}

pub(crate) fn motion(tree: Option<&UiTree>, point: [f32; 2], state: &mut EditorState) {
    let edit = editable(state);
    let doc = state.surface_preview.graph.as_mut().unwrap();
    let Some(drag) = &doc.drag else { return };
    let is_orbit = matches!(drag, Drag::OrbitPreview { .. });
    let is_val = matches!(drag, Drag::Value { .. });
    let inside = tree.is_some_and(|tree| if is_val || is_orbit { inside_window(tree, point) } else { inside_canvas(tree, point) });
    if (edit || is_orbit) && inside && doc.confirm.is_none() { update_drag(doc, point); } else { doc.cancel(); }
}

pub(crate) fn wheel(delta: MouseScrollDelta, tree: Option<&UiTree>, point: [f32; 2], state: &mut EditorState) {
    if !editable(state) { return; }
    let doc = state.surface_preview.graph.as_mut().unwrap();
    let dy = match delta { MouseScrollDelta::LineDelta(_, y) => y, MouseScrollDelta::PixelDelta(p) => p.y as f32 / 120.0 };
    if !dy.is_finite() || dy == 0.0 { return; }
    if doc.show_wgsl && tree.is_some_and(|t| hover_name(t, point[0], point[1]).starts_with("GraphWgsl")) {
        let lines = doc.last_wgsl.lines().count();
        let next = (doc.wgsl_scroll as i32 - (dy * 3.0).round() as i32).max(0) as usize;
        doc.wgsl_scroll = next.min(lines.saturating_sub(1));
        return;
    }
    let Some(canvas) = tree.filter(|tree| inside_canvas(tree, point)).and_then(canvas) else { return };
    if doc.drag.is_some() || doc.confirm.is_some() { return; }
    let zoom = (doc.zoom * 1.12_f32.powf(dy.clamp(-8.0, 8.0))).clamp(0.5, 1.75);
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
    if search_menu::handle_key(doc, input, mods) { return; }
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
    if shortcut && !input.repeat && doc.drag.is_none() && doc.text_field.is_none() && doc.number.is_none() {
        match code {
            Some(KeyCode::KeyC) => { layout_ops::copy_selected(doc); return; }
            Some(KeyCode::KeyV) => { layout_ops::paste_clipboard(doc, [32.0, 32.0]); return; }
            Some(KeyCode::KeyD) => { layout_ops::duplicate_selected(doc); return; }
            Some(KeyCode::KeyG) => { layout_ops::group_selected(doc); return; }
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
    } else if !input.repeat {
        match code {
            Some(KeyCode::Delete) => delete(doc),
            Some(KeyCode::KeyF) => action(state, "GraphFit"),
            Some(KeyCode::KeyG) => doc.snap_to_grid = !doc.snap_to_grid,
            Some(KeyCode::KeyL) => layout_ops::auto_layout(doc),
            Some(KeyCode::Space) => {
                if let Some(rect) = doc.canvas.get() {
                    search_menu::open_centered(doc, rect);
                }
            }
            _ => {}
        }
    }
}

pub(crate) fn text(state: &mut EditorState, text: &str) {
    if !editable(state) || text.is_empty() { return; }
    let doc = state.surface_preview.graph.as_mut().unwrap();
    if doc.confirm.is_some() { return; }
    if search_menu::insert_text(doc, text) { return; }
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
#[path = "input_tests.rs"]
mod tests;
