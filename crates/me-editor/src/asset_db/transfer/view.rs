use super::{Mode, Phase, Session};
use crate::{kit, state::EditorState, theme_ext::pk};
use me_ui::{FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};

fn row(tree: &mut UiTree, parent: UiNodeId, id: &str, height: f32) -> UiNodeId {
    let node = kit::row(tree, id, height, 5.0, [12.0, 12.0]);
    tree.add_child(parent, node);
    node
}

fn button(tree: &mut UiTree, state: &EditorState, row: UiNodeId, id: &str, label: &str) {
    let node = kit::text_btn(tree, state, id, None, label, false, 24.0, true, id == "TransferConfirm", pk::TEXT);
    tree.add_child(row, node);
}

fn path_field(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, s: &Session, width: f32) {
    let bar = row(tree, parent, "TransferFile", 36.0);
    let editing = s.editing();
    let paste = editing && width >= 310.0;
    let node = tree.spawn("TransferPath", WidgetKind::Panel, UiStyle {
        direction: FlexDir::Row, width: Some(0.0), flex_grow: 1.0, height: Some(26.0), pad: Some([6.0, 2.0, 6.0, 2.0]),
        border_width: 1.0, border_color: if editing { pk::PINK } else { pk::BTN_BORDER }, fill_color: pk::INPUT,
        corner_radius: 4.0, clip_children: true, ..Default::default()
    });
    let mut edit = s.field.edit.clone();
    if editing { edit.set_preedit(&state.ime_preedit, s.field.preedit, Default::default()); }
    let display = edit.display(&s.field.path, Default::default(), editing);
    let available = (width - 40.0 - if paste { kit::text_btn_width("Paste", false, false) + 5.0 } else { 0.0 }).max(1.0);
    let line = kit::editable_line(tree, "TransferPath", "Path to .mepackage", &display, available, &s.field.scroll, editing);
    tree.add_child(node, line);
    tree.add_child(bar, node);
    if paste { button(tree, state, bar, "TransferPaste", "Paste"); }
}

pub(crate) fn draw(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, width: f32, height: f32) {
    let Some(s) = state.asset_transfer.session.as_deref().filter(|s| s.project == state.project_root) else { return; };
    let exporting = matches!(s.mode, Mode::Export(_));
    let done = matches!(s.phase, Phase::Done(_));
    let (summary, report) = match &s.phase {
        Phase::Input => ("Choose a package".to_owned(), "Use a full path or a project-relative path. You can also drop a single .mepackage on the Project panel to preview it."),
        Phase::Failed(reason) => ("Cannot continue".into(), reason.as_str()),
        Phase::Review(plan) => (plan.summary.clone(), plan.report.as_str()),
        Phase::Done(plan) => (format!("{} · {}", if exporting { "Exported" } else { "Imported" }, plan.summary), plan.report.as_str()),
        _ if s.writing() => ("Checking files and saving…".into(), "Keep the editor open until the transfer finishes."),
        _ => ("Preparing preview…".into(), "Checking saved assets and their metadata."),
    };
    path_field(tree, parent, state, s, width);
    let title = row(tree, parent, "TransferSummaryRow", 24.0);
    let tone = if matches!(s.phase, Phase::Failed(_)) { pk::ERR } else { pk::HI };
    let heading = kit::text_grow(tree, "TransferSummary", &summary, 12.0, tone, FontKind::SansSemibold);
    tree.add_child(title, heading);

    let hint = height >= 210.0 && !done;
    if hint {
        let info = row(tree, parent, "TransferNotice", 23.0);
        let label = if exporting { "Saved assets and dependencies only" } else { "Existing assets will not be overwritten" };
        let text = kit::text_grow(tree, "TransferHint", label, 12.0, pk::MUTED, FontKind::Sans);
        tree.add_child(info, text);
    }
    let h = (height - 132.0 - if hint { 23.0 } else { 0.0 }).max(18.0);
    let w = (width - 28.0).max(1.0);
    let viewport = row(tree, parent, "TransferReport", h + 2.0);
    tree.get_mut(viewport).unwrap().style.clip_children = true;
    let start = *s.pages.last().unwrap_or(&0);
    let text = crate::package_preview::page(&report[start..], w, h);
    s.next.set((start + text.len() < report.len()).then_some(start + text.len()));
    let text = tree.spawn("TransferItems", WidgetKind::Label { text: text.into(), font_size: 12.0 },
        UiStyle { width: Some(w), height: Some(h), text_color: pk::TEXT, font: FontKind::Sans, ..Default::default() });
    tree.add_child(viewport, text);
    let nav = row(tree, parent, "TransferNavigation", 30.0);
    if !s.writing() {
        let label = if matches!(s.phase, Phase::Failed(_)) { "Copy Error" } else { "Copy Path" };
        if !s.field.path.is_empty() && width >= 300.0 { button(tree, state, nav, "TransferCopy", label); }
        let position = kit::text_grow(tree, "TransferPage", &format!("Page {}", s.pages.len()), 12.0, pk::MUTED, FontKind::Sans);
        tree.add_child(nav, position);
        if s.pages.len() > 1 { button(tree, state, nav, "TransferPrev", "Prev"); }
        if s.next.get().is_some() { button(tree, state, nav, "TransferNext", "Next"); }
        let actions = row(tree, parent, "TransferActions", 38.0);
        if matches!(s.phase, Phase::Review(_)) {
            button(tree, state, actions, "TransferConfirm", if exporting { "Export" } else { "Import" });
        }
        if s.editing() { button(tree, state, actions, "TransferPreview", "Preview"); }
        button(tree, state, actions, "TransferClose", if done { "Close" } else { "Cancel" });
    }
}
