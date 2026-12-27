use super::{command, picker};
use crate::{font_importer, font_settings_ui, state::{ActiveModal, EditorState, FocusPanel, FocusedInput}};
use me_app::App;
use me_ui::{UiNode, UiRect, UiTree, WidgetKind};
use std::cell::RefMut;
use winit::keyboard::KeyCode;

pub(crate) struct FocusRegistration<'a> {
    focus: RefMut<'a, Vec<(String, UiRect)>>,
    state: &'a EditorState,
    project: bool,
    picker: bool,
    active: bool,
}

impl<'a> FocusRegistration<'a> {
    pub(crate) fn new(state: &'a EditorState) -> Self {
        let mut focus = state.font_ui.focus_order.borrow_mut();
        focus.clear();
        let project = font_settings_ui::active(state);
        let picker = picker::active(state);
        Self { focus, state, project, picker, active: !picker && (project || state.active_modal == ActiveModal::None) }
    }

    pub(crate) fn visit(&mut self, node: &UiNode) {
        if !self.active || !matches!(node.kind, WidgetKind::Button { .. } | WidgetKind::TextInput { .. }) { return; }
        let id = node.name.as_str();
        let belongs = if self.project { id.starts_with("ProjFont") }
            else { id.starts_with("FontImport") || id.starts_with("FontSpecimen") || id.starts_with("FontFace") || id.starts_with("FontReset")
                || id.starts_with("FontDraft") || id == "FontReimportBtn" || id.starts_with("UiTextFont") || id.starts_with("UiTextFb")
                || id.starts_with("Btn_FontSourceSelect") || matches!(id, "Fold_UiTextFallbacks" | "UiTextOpenProjFontsBtn" | "UiTextMissingGlyphAddBtn") };
        if belongs && !id.contains("::") { self.focus.push((node.name.clone(), node.computed_rect)); }
    }

    pub(crate) fn finish(mut self, inspector: Option<UiRect>, settings_pane: Option<UiRect>, settings_content: Option<UiRect>) {
        if self.project && let (Some(content), Some(pane)) = (settings_content, settings_pane) {
            self.state.font_settings.scroll_max.set((content.height - pane.height + 14.0 + 9.0).max(0.0));
        }
        if self.picker { return; }
        self.focus.sort_by(|a, b| a.1.y.total_cmp(&b.1.y).then(a.1.x.total_cmp(&b.1.x)));
        self.state.font_ui.viewport.set(if self.project { settings_pane } else { inspector });
    }
}

pub(crate) fn text(state: &mut EditorState, value: &str) -> bool {
    picker::text(state, value) || font_importer::text(state, value)
}

pub(crate) fn key(state: &mut EditorState, app: &mut App, code: Option<KeyCode>, value: Option<&str>, ctrl: bool, shift: bool, alt: bool) -> bool {
    if picker::key(state, app, code, value, ctrl) || font_importer::key(state, code, value, ctrl) { return true; }
    let project = font_settings_ui::active(state);
    if project && ctrl {
        match code {
            Some(KeyCode::KeyZ) => return font_settings_ui::command(if shift { "ProjFontRedoBtn" } else { "ProjFontUndoBtn" }, state, app),
            Some(KeyCode::KeyY) => return font_settings_ui::command("ProjFontRedoBtn", state, app),
            _ => {}
        }
    }
    if project && code == Some(KeyCode::Escape) {
        state.active_modal = ActiveModal::None;
        state.font_ui.focus = None;
        return true;
    }
    if !project && state.focused_input != FocusedInput::None {
        state.font_ui.focus = None;
        return false;
    }
    let importer = state.selected_asset.as_ref().is_some_and(|path| font_importer::recognizes(path)) &&
        matches!(state.focus_panel, FocusPanel::Project | FocusPanel::Assets | FocusPanel::Inspector);
    if !project && !importer && (state.font_ui.focus.is_none() || state.focus_panel != FocusPanel::Inspector) { return false; }
    let focus = state.font_ui.focus.clone();
    if !ctrl && alt && project && matches!(code, Some(KeyCode::ArrowUp | KeyCode::ArrowDown)) {
        if let Some(index) = focus.as_deref().and_then(|id| id.rsplit_once('_')).and_then(|(_, i)| i.parse::<usize>().ok()) {
            let up = code == Some(KeyCode::ArrowUp);
            let move_id = format!("ProjFont{}_{index}", if up { "Up" } else { "Down" });
            let draft = state.font_settings.disk.clone();
            font_settings_ui::command(&move_id, state, app);
            if state.font_settings.disk != draft {
                state.font_ui.focus = Some(format!("ProjFontPick_{}", if up { index.saturating_sub(1) } else { index + 1 }));
            }
        }
        return true;
    }
    if ctrl || alt { return false; }
    if code == Some(KeyCode::Tab) {
        let next = {
            let order = state.font_ui.focus_order.borrow();
            if order.is_empty() { return project; }
            let i = order.iter().position(|(id, _)| Some(id) == focus.as_ref());
            order[if shift { i.map_or(order.len() - 1, |i| (i + order.len() - 1) % order.len()) } else { i.map_or(0, |i| (i + 1) % order.len()) }].clone()
        };
        state.font_ui.focus = Some(next.0);
        let Some(view) = state.font_ui.viewport.get() else { return true; };
        let delta = if next.1.y < view.y + 4.0 { next.1.y - view.y - 4.0 }
            else { (next.1.y + next.1.height - view.y - view.height + 4.0).max(0.0) };
        if project { state.font_settings.scroll = (state.font_settings.scroll + delta).clamp(0.0, state.font_settings.scroll_max.get()); }
        else { state.insp_scroll = (state.insp_scroll + delta).clamp(0.0, state.scroll_max.get()[3]); }
        return true;
    }
    if matches!(code, Some(KeyCode::Enter | KeyCode::Space)) && let Some(id) = focus {
        return font_settings_ui::command(&id, state, app) || font_importer::command(&id, state, app, None) || command(&id, state, app);
    }
    false
}

pub(crate) fn wheel(tree: &UiTree, state: &mut EditorState, app: &App, point: [f32; 2], lines: f32) -> bool {
    let over = |name| crate::controls_ctx::region_at(tree, point[0], point[1], &[name]).is_some();
    if picker::active(state) && over(picker::POPUP) {
        picker::scroll(state, app, lines);
        return true;
    }
    if font_settings_ui::active(state) && over("SettingsPane") {
        state.font_settings.scroll = (state.font_settings.scroll - lines * 60.0).clamp(0.0, state.font_settings.scroll_max.get());
        return true;
    }
    false
}
