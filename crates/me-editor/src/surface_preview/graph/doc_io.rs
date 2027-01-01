//! Document undo/redo/cancel, save, action dispatch, and SubGraph drill-down navigation.
use super::{Confirm, Document, Drag, EditorState, Snapshot, SubGraphMeta, WindowAction, editable, ext_input, input, render_state_ui, view};
use me_asset::surface_shader::graph::{Graph, Kind, read_graph};

impl Document {
    pub(super) fn restore(&mut self, snap: Snapshot) -> Snapshot {
        self.cancel();
        if !snap.graph.nodes.iter().any(|node| Some(node.id) == self.selection) {
            self.select(None);
        }
        self.selected_nodes.retain(|id| snap.graph.nodes.iter().any(|n| n.id == *id));
        let layout_only = is_layout_only_diff(&snap, &self.graph, &self.subgraph);
        self.depth_write_override = render_state_ui::inferred_depth_override(&snap.graph.render_state);
        if !layout_only {
            self.queue();
        }
        Snapshot {
            graph: std::mem::replace(&mut self.graph, snap.graph),
            subgraph: std::mem::replace(&mut self.subgraph, snap.subgraph),
        }
    }

    pub(super) fn undo(&mut self) {
        if let Some(snap) = self.undo.pop() {
            let prior = self.restore(snap);
            self.redo.push(prior);
        }
    }

    pub(super) fn redo(&mut self) {
        if let Some(snap) = self.redo.pop() {
            let prior = self.restore(snap);
            self.undo.push(prior);
        }
    }

    pub(super) fn cancel(&mut self) {
        self.search_menu = None;
        match self.drag.take() {
            Some(Drag::Move { origins, .. }) => {
                for (id, origin) in origins {
                    if let Some(node) = self.graph.nodes.iter_mut().find(|node| node.id == id) {
                        node.at = origin;
                    }
                }
            }
            Some(Drag::GroupMove { group_id, group_origin, members, .. }) => {
                if let Some(g) = self.graph.groups.iter_mut().find(|g| g.id == group_id) {
                    g.at = group_origin;
                }
                for (id, origin) in members {
                    if let Some(node) = self.graph.nodes.iter_mut().find(|n| n.id == id) {
                        node.at = origin;
                    }
                }
            }
            Some(Drag::NoteMove { note_id, origin, .. }) => {
                if let Some(n) = self.graph.notes.iter_mut().find(|n| n.id == note_id) {
                    n.at = origin;
                }
            }
            Some(Drag::OrbitPreview { origin, .. }) => self.orbit = origin,
            Some(Drag::Pan { origin, .. }) => self.pan = origin,
            Some(Drag::Value { axis, initial, .. }) => self.set_value(axis, initial),
            _ => {}
        }
        if self.number.take().is_some() { self.notice.clear(); }
        if self.text_field.take().is_some() { self.notice.clear(); }
    }

    pub(super) fn save(&mut self, state: &mut EditorState) -> Result<(), String> {
        if let Some(meta) = &self.subgraph {
            let asset = meta.to_asset(&self.graph);
            let ron = asset.to_ron()?;
            self.compile_current().map_err(|d| d.message)?;
            self.source.save(state, &ron)?;
            self.saved = self.snapshot();
            self.error = None;
            self.diagnostic = None;
            self.notice = "Saved".into();
            state.refresh_assets();
            return Ok(());
        }
        let compiled = self.compile_current().map_err(|d| d.message)?;
        self.source.save(state, &compiled.source)?;
        if let Ok(Some(synced)) = read_graph(&compiled.source) {
            for node in &mut self.graph.nodes {
                if let Kind::SubGraph(r) = &mut node.kind
                    && let Some(Kind::SubGraph(sr)) = synced.nodes.iter().find(|sn| sn.id == node.id).map(|sn| &sn.kind)
                {
                    r.hash.clone_from(&sr.hash);
                }
            }
        }
        self.saved = self.snapshot();
        self.error = None;
        self.diagnostic = None;
        self.notice = "Saved".into();
        state.surface_preview.grid = None;
        Ok(())
    }
}

pub(super) fn is_layout_only_diff(before: &Snapshot, graph: &Graph, subgraph: &Option<SubGraphMeta>) -> bool {
    if before.subgraph != *subgraph
        || before.graph.links != graph.links
        || before.graph.render_state != graph.render_state
        || before.graph.properties != graph.properties
        || before.graph.keywords != graph.keywords
        || before.graph.nodes.len() != graph.nodes.len()
    {
        return false;
    }
    before.graph.nodes.iter().zip(graph.nodes.iter()).all(|(a, b)| a.id == b.id && a.kind == b.kind)
}

pub(super) fn open_subgraph_drilldown(state: &mut EditorState, rel_path: &str) {
    let Some(current_doc) = state.surface_preview.graph.as_ref() else { return };
    if current_doc.dirty() {
        state.surface_preview.graph.as_mut().unwrap().notice = "Save or discard changes before opening SubGraph.".into();
        return;
    }
    let target = current_doc.project.join(rel_path);
    if !target.is_file() {
        state.surface_preview.graph.as_mut().unwrap().fail(format!("SubGraph not found: {rel_path}"));
        return;
    }
    let mut stack = current_doc.nav_stack.clone();
    stack.push(current_doc.path.clone());
    match Document::load(state, &target) {
        Ok(mut next) => {
            next.nav_stack = stack;
            state.selected_asset = Some(target);
            state.surface_preview.graph = Some(next);
        }
        Err(err) => {
            state.surface_preview.graph.as_mut().unwrap().fail(err);
        }
    }
}

pub(super) fn navigate_back(state: &mut EditorState) {
    let Some(current_doc) = state.surface_preview.graph.as_ref() else { return };
    if current_doc.dirty() {
        state.surface_preview.graph.as_mut().unwrap().notice = "Save or discard changes before returning.".into();
        return;
    }
    let mut stack = current_doc.nav_stack.clone();
    let Some(parent) = stack.pop() else { return };
    match Document::load(state, &parent) {
        Ok(mut prev) => {
            prev.nav_stack = stack;
            state.selected_asset = Some(parent);
            state.surface_preview.graph = Some(prev);
        }
        Err(err) => {
            state.surface_preview.graph.as_mut().unwrap().fail(err);
        }
    }
}

pub(super) fn action(state: &mut EditorState, name: &str) {
    let can_edit = editable(state);
    let Some(mut doc) = state.surface_preview.graph.take() else { return };
    let outcome = match name {
        "GraphCancel" => { doc.confirm = None; None }
        "GraphFit" => { if let Some(rect) = doc.canvas.get() { view::fit(&mut doc, rect); } None }
        "GraphTitle" | "GraphMax" | "GraphMin" => {
            state.window_action = Some(match name {
                "GraphMax" => WindowAction::ToggleMaximize,
                "GraphMin" => WindowAction::Minimize,
                _ => WindowAction::Drag,
            });
            None
        }
        "GraphClose" | "GraphReload" | "GraphQuit" if name != "GraphReload" || can_edit => {
            let next = match name {
                "GraphQuit" => Confirm::Quit,
                "GraphReload" => Confirm::Reload,
                _ => Confirm::Close,
            };
            if doc.dirty() { doc.confirm = Some(next); None } else { Some(next) }
        }
        "GraphDiscard" => doc.confirm.take(),
        "GraphSave" | "GraphSaveChanges" if can_edit => {
            let next = doc.confirm.take();
            if !input::commit_number(&mut doc) || !ext_input::commit_text(&mut doc) { None }
            else if let Err(error) = doc.save(state) { doc.fail(error); None }
            else { next }
        }
        _ => None,
    };
    match outcome {
        Some(Confirm::Reload) if can_edit => match Document::load(state, &doc.path) {
            Ok(fresh) => doc = fresh,
            Err(error) => doc.fail(error),
        },
        Some(Confirm::Close | Confirm::Quit) => {
            state.hovered.clear();
            state.ime_preedit.clear();
            state.focus_panel = crate::state::FocusPanel::Project;
            if outcome == Some(Confirm::Quit) { state.window_action = Some(WindowAction::Close); }
            return;
        }
        _ => {}
    }
    state.surface_preview.graph = Some(doc);
}
