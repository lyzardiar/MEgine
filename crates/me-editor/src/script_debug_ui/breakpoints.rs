use super::{ScriptDebugUiState, view::button};
use crate::{kit, state::EditorState, theme_ext::{OpenMenu, pk}};
use me_script::SourceLocation;
use me_ui::{FontKind, UiNodeId, UiTree, icons::lucide as ic};

const JUMP: &str = "DbgBreakpointJump_";
const REMOVE: &str = "DbgBreakpointRemove_";

impl ScriptDebugUiState {
    pub(super) fn publish_local_breakpoints(&self, path: &str) {
        if let Some(service) = &self.service {
            let lines = self.local_points.get(path).into_iter().flatten().copied().collect();
            service.set_local_breakpoints(path.into(), lines);
        }
    }

    pub(super) fn remove_local_breakpoint(&mut self, path: &str, line: u32) -> bool {
        let Some(lines) = self.local_points.get_mut(path) else { return false };
        if !lines.remove(&line) { return false; }
        if lines.is_empty() { self.local_points.remove(path); }
        self.publish_local_breakpoints(path);
        true
    }
}

pub(super) fn command(state: &mut EditorState, name: &str) -> bool {
    if !state.code.debugger.native || state.open_menu != OpenMenu::ScriptDebugPopover { return false; }
    if name == "DbgShowBreakpoints" {
        state.code.debugger.breakpoint_start = Some(0);
        state.code.debugger.inspection.editing = false;
        return true;
    }
    if state.code.debugger.breakpoint_start.is_none() { return false; }
    if name == "DbgBreakpointBack" {
        state.code.debugger.breakpoint_start = None;
        return true;
    }
    if let Some(start) = name.strip_prefix("DbgBreakpointPrev_").or_else(|| name.strip_prefix("DbgBreakpointNext_")).and_then(|start| start.parse().ok()) {
        state.code.debugger.breakpoint_start = Some(start);
        return true;
    }
    let remove = name.starts_with(REMOVE);
    let Some((line, path)) = name.strip_prefix(if remove { REMOVE } else { JUMP }).and_then(|key| key.split_once('/')) else { return false };
    let Ok(line) = line.parse() else { return false };
    if remove {
        if state.code.debugger.remove_local_breakpoint(path, line) { state.status_message = format!("Breakpoint removed · {path}:{line}"); }
    } else if state.code.debugger.local_points.get(path).is_some_and(|lines| lines.contains(&line)) {
        if !crate::code_editor::open_script_location(state, &SourceLocation { script_path: path.into(), line, col: 1 }) {
            state.status_message = format!("Script source unavailable · {path}:{line}");
        }
    }
    true
}

pub(super) fn entry(tree: &mut UiTree, state: &EditorState, width: f32) -> UiNodeId {
    let label = if width >= 88.0 { "Breakpoints" } else { "" };
    let node = button(tree, state, "DbgShowBreakpoints", Some(ic::CIRCLE), label, width, 22.0, pk::TEXT, pk::INPUT, true);
    tree.get_mut(node).unwrap().accessible_label = Some("Breakpoints".into());
    node
}

pub(super) struct List { start: usize, rows: usize, total: usize }

impl List {
    pub(super) fn new(state: &EditorState, height: f32) -> Option<Self> {
        let start = state.code.debugger.breakpoint_start?;
        let total: usize = state.code.debugger.local_points.values().map(|lines| lines.len()).sum();
        let rows = ((height - 40.0) / 25.0).floor().clamp(1.0, 6.0) as usize;
        Some(Self { start: start.min(total.saturating_sub(1)), rows, total })
    }

    pub(super) fn height(&self) -> f32 { 40.0 + 25.0 * self.rows.min(self.total.saturating_sub(self.start).max(1)) as f32 }

    pub(super) fn build(&self, tree: &mut UiTree, menu: UiNodeId, state: &EditorState, width: f32) {
        let header = kit::row(tree, "DbgBreakpointsHeader", 22.0, 3.0, [0.0; 2]);
        tree.add_child(menu, header);
        let back = icon(tree, state, "DbgBreakpointBack", ic::ARROW_LEFT, "Back to debugger", true);
        tree.add_child(header, back);
        let label = kit::text_grow(tree, "DbgBreakpointsTitle", "Breakpoints", 11.0, pk::TEXT, FontKind::SansSemibold);
        tree.add_child(header, label);
        let next = self.start + self.rows;
        let has_next = next < self.total;
        for (id, glyph, label, enabled) in [
            (format!("DbgBreakpointPrev_{}", self.start.saturating_sub(self.rows)), ic::CHEVRON_UP, "Previous breakpoints", self.start > 0),
            (format!("DbgBreakpointNext_{}", if has_next { next } else { self.start }), ic::CHEVRON_DOWN, "Next breakpoints", has_next),
        ] {
            let node = icon(tree, state, &id, glyph, label, enabled);
            tree.add_child(header, node);
        }
        if self.total == 0 {
            let text = kit::text(tree, "DbgBreakpointsEmpty", "No editor breakpoints", 11.0, pk::MUTED, FontKind::Sans, Some(width));
            tree.add_child(menu, text);
        }
        let points = state.code.debugger.local_points.iter().flat_map(|(path, lines)| lines.iter().map(move |line| (path, line)));
        for (path, line) in points.skip(self.start).take(self.rows) {
            let row = kit::row(tree, format!("DbgBreakpointRow_{line}/{path}"), 22.0, 3.0, [0.0; 2]);
            let label = match path.rsplit_once('/') {
                Some((folder, file)) => format!("{line} · {file} · {folder}"),
                None => format!("{line} · {path}"),
            };
            let jump = button(tree, state, &format!("{JUMP}{line}/{path}"), None, &label, (width - 25.0).max(0.0), 22.0, pk::TEXT, pk::INPUT, true);
            tree.get_mut(jump).unwrap().accessible_label = Some(format!("Go to {path}:{line}"));
            let remove = icon(tree, state, &format!("{REMOVE}{line}/{path}"), ic::X, &format!("Remove editor breakpoint {path}:{line}"), true);
            tree.add_child(row, jump);
            tree.add_child(row, remove);
            tree.add_child(menu, row);
        }
    }
}

fn icon(tree: &mut UiTree, state: &EditorState, name: &str, glyph: char, label: &str, enabled: bool) -> UiNodeId {
    let node = button(tree, state, name, Some(glyph), "", 22.0, 22.0, pk::TEXT, pk::INPUT, enabled);
    tree.get_mut(node).unwrap().accessible_label = Some(label.into());
    node
}

#[cfg(test)]
mod tests;
