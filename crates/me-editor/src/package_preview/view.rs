use super::{QUERIES, Session};
use crate::{kit, state::EditorState, theme_ext::pk};
use me_ui::{FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};
use unicode_segmentation::UnicodeSegmentation;

pub(crate) fn page(text: &str, width: f32, height: f32) -> &str {
    if text.is_empty() { return text; }
    // Bound each layout probe, and leave a possibly incomplete final grapheme for the next page.
    let sample = &text[..text.floor_char_boundary(2048)];
    let mut ends: Vec<_> = sample.grapheme_indices(true).take(384).map(|(offset, ch)| offset + ch.len()).collect();
    if sample.len() < text.len() && ends.len() > 1 && ends.last() == Some(&sample.len()) { ends.pop(); }
    let fit = ends.partition_point(|&end| kit::wrapped_text_height(&sample[..end], 12.0, FontKind::Sans, width) <= height);
    let visible = &sample[..ends[fit.saturating_sub(1)]];
    // Keep complete report sections together. Long sections still advance by grapheme.
    if visible.len() < text.len() && let Some(end) = visible.rfind("\n\n") && end > 0 {
        return &visible[..end + 2];
    }
    visible
}

fn row(tree: &mut UiTree, parent: UiNodeId, id: &str, height: f32) -> UiNodeId {
    let node = kit::row(tree, id, height, 5.0, [12.0, 12.0]);
    tree.add_child(parent, node);
    node
}

fn button(tree: &mut UiTree, state: &EditorState, row: UiNodeId, id: &str, label: &str, active: bool) {
    let node = kit::text_btn(tree, state, id, None, label, false, 24.0, true, active, pk::TEXT);
    tree.add_child(row, node);
}

pub(crate) fn draw(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, width: f32, height: f32) {
    let Some(session) = state.package_preview.session.as_ref().filter(|session| session.root == state.project_root) else { return; };
    let first = row(tree, parent, "AssetPackagesChecks", 31.0);
    let second = row(tree, parent, "AssetPackagesPlans", 29.0);
    for (index, &(id, label, query)) in QUERIES.iter().enumerate() {
        button(tree, state, if index < 3 { first } else { second }, id, label, session.query == query);
    }
    button(tree, state, second, "AssetPackagesRefresh", "Refresh", false);
    let header = row(tree, parent, "AssetPackagesSummaryRow", 25.0);
    let summary = session.output.as_ref().map_or("Checking local files…", |output| output.summary);
    let tone = if session.output.as_ref().is_some_and(|output| output.blocked) { pk::WARN } else { pk::HI };
    let title = kit::text_grow(tree, "AssetPackagesSummary", &format!("Read-only · {summary}"), 12.0, tone, FontKind::SansSemibold);
    tree.add_child(header, title);
    if let Some(output) = &session.output { draw_output(tree, parent, state, session, &output.text, width, height); }
}

fn draw_output(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, session: &Session, text: &str, width: f32, height: f32) {
    let height = (height - 122.0).max(18.0);
    let width = (width - 28.0).max(1.0);
    let start = *session.pages.last().unwrap_or(&0);
    let text_page = page(&text[start..], width, height);
    let end = start + text_page.len();
    session.next.set((end < text.len()).then_some(end));
    let viewport = row(tree, parent, "AssetPackagesReport", height + 3.0);
    tree.get_mut(viewport).unwrap().style.clip_children = true;
    let node = tree.spawn("AssetPackagesReportText", WidgetKind::Label { text: text_page.into(), font_size: 12.0 },
        UiStyle { width: Some(width), height: Some(height), text_color: pk::TEXT, font: FontKind::Sans, ..Default::default() });
    tree.add_child(viewport, node);
    let footer = row(tree, parent, "AssetPackagesNavigation", 32.0);
    let position = kit::text_grow(tree, "AssetPackagesPage", &format!("Page {}", session.pages.len()), 12.0, pk::MUTED, FontKind::Sans);
    tree.add_child(footer, position);
    if session.pages.len() > 1 { button(tree, state, footer, "AssetPackagesPrev", "Prev", false); }
    if session.next.get().is_some() { button(tree, state, footer, "AssetPackagesNext", "Next", false); }
}
