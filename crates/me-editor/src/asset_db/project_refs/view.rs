use super::{ActiveModal, EditorState, Ordering, PAGE, Session, Tab};
use crate::{kit, theme_ext::pk};
use me_ui::{Align, FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind, icons::lucide as ic};

fn line(tree: &mut UiTree, parent: UiNodeId, id: &str, height: f32) -> UiNodeId {
    let row = kit::row(tree, id, height, 4.0, [12.0, 12.0]);
    tree.add_child(parent, row);
    row
}

fn label(tree: &mut UiTree, parent: UiNodeId, id: &str, text: &str, color: [f32; 4]) {
    let content = kit::text_grow(tree, id, text, 12.0, color, FontKind::Sans);
    tree.add_child(parent, content);
}

fn button(tree: &mut UiTree, state: &EditorState, row: UiNodeId, id: &str, title: &str, active: bool) {
    let button = kit::text_btn(tree, state, id, None, title, false, 23.0, true, active, if active { pk::HI } else { pk::TEXT });
    tree.add_child(row, button);
}

fn summary(session: &Session, state: &EditorState, compact: bool) -> (String, bool) {
    if session.stale(state) { return ("Project changed · Recheck to navigate".into(), true); }
    match session.job.output.get() {
        None => {
            let entries = session.job.progress.entries.load(Ordering::Relaxed);
            let docs = session.job.progress.documents.load(Ordering::Relaxed);
            (format!("Checking…  {entries} entries  ·  {docs} documents"), false)
        }
        Some(Err(error)) => (error.clone(), true),
        Some(Ok(r)) => {
            let issues = r.problem_count;
            let docs = r.documents;
            let count = session.rows().len();
            let text = if session.tab == Tab::Issues && issues > count {
                format!("First {count} of {issues} issues · Partial results")
            } else if compact {
                format!("{count} results · {docs} docs · {issues} issues")
            } else {
                format!("{count} results   /   {docs} saved documents checked   /   {issues} issues")
            };
            (text, issues > 0)
        }
    }
}

pub(crate) fn build(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, width: f32, height: f32) {
    if state.active_modal != ActiveModal::AssetReferences { return; }
    let Some(s) = &state.project_refs else { return; };
    let compact = width < 490.0;
    let tiny = height < 302.0;
    let header = line(tree, parent, "ProjectRefsTargetRow", 32.0);
    let name = if s.slice > 0 { format!("{}  #{}", s.target, s.slice) } else { s.target.clone() };
    label(tree, header, "ProjectRefsTarget", &name, pk::HI);
    if s.job.output.get().is_some() {
        let refresh = kit::icon_btn(tree, state, "ProjectRefsRefresh", ic::REFRESH_CW, 24.0, 13.0, false, pk::TEXT);
        tree.get_mut(refresh).unwrap().accessible_label = Some("Recheck saved references".into());
        tree.add_child(header, refresh);
    }
    let tabs = line(tree, parent, "ProjectRefsTabs", 29.0);
    button(tree, state, tabs, "ProjectRefsUsed", "Used By", s.tab == Tab::Owners);
    button(tree, state, tabs, "ProjectRefsUses", if compact { "Uses" } else { "Dependencies" }, s.tab == Tab::Dependencies);
    button(tree, state, tabs, "ProjectRefsIssues", "Issues", s.tab == Tab::Issues);
    if s.tab != Tab::Issues {
        let depth = match (s.all, compact) {
            (true, true) => "All", (false, true) => "Direct",
            (true, false) => "Include indirect", (false, false) => "Direct only",
        };
        button(tree, state, tabs, "ProjectRefsDepth", depth, s.all);
    }

    let (status, warn) = summary(s, state, compact);
    let stats = line(tree, parent, "ProjectRefsSummary", 23.0);
    label(tree, stats, "ProjectRefsCount", &status, if warn { pk::WARN } else { pk::TEXT });
    let rows = s.rows();
    let footer_height = if tiny { 31.0 } else { 52.0 };
    let available = (height - 86.0 - footer_height).max(78.0);
    let row_height = (available / PAGE as f32).floor();
    let list = tree.spawn("ProjectRefsList", WidgetKind::Panel, UiStyle {
        height: Some(available), gap: 0.0, flex_shrink: 0.0, clip_children: true, direction: FlexDir::Column,
        ..Default::default()
    });
    tree.add_child(parent, list);
    if rows.is_empty() && s.ready().is_some() {
        let text = match s.tab {
            Tab::Owners => "No saved references found in checked documents.",
            Tab::Dependencies => "No dependencies found in supported fields.",
            Tab::Issues => "No issues reported by this scan.",
        };
        let empty = line(tree, list, "ProjectRefsEmpty", 32.0);
        label(tree, empty, "ProjectRefsEmptyLabel", text, pk::MUTED);
    }
    for (i, item) in rows.iter().enumerate().skip(s.page * PAGE).take(PAGE) {
        let id = format!("ProjectRefsRow_{i}");
        let row = line(tree, list, &id, row_height);
        if i % 2 == 0 { tree.get_mut(row).unwrap().style.fill_color = pk::TITLE; }
        let detail = if item.depth > 1 { format!("{} hops · {}", item.depth, item.detail) } else { item.detail.clone() };
        if row_height >= 36.0 {
            let texts = tree.spawn(format!("{id}::body"), WidgetKind::Panel, UiStyle {
                direction: FlexDir::Column, gap: 0.0, flex_grow: 1.0, width: Some(0.0), height: Some(35.0),
                align_items: Some(Align::Stretch), clip_children: true, ..Default::default()
            });
            tree.add_child(row, texts);
            for (suffix, value, size, color) in [
                ("path", &item.path, 12.0, pk::HI), ("detail", &detail, 11.0, if item.depth == 0 { pk::WARN } else { pk::MUTED })
            ] {
                let node = kit::text(tree, format!("{id}::{suffix}"), value, size, color, FontKind::Sans, None);
                tree.get_mut(node).unwrap().style.width = None;
                tree.add_child(texts, node);
            }
        } else {
            label(tree, row, &format!("{id}::short"), &format!("{} · {detail}", item.path), pk::TEXT);
        }
        if s.tab != Tab::Issues && !s.stale(state) {
            let reveal = kit::icon_btn(tree, state, &s.reveal_id(i), ic::FOLDER_OPEN,
                row_height.clamp(15.0, 24.0), 13.0, false, pk::TEXT);
            tree.get_mut(reveal).unwrap().accessible_label = Some(format!("Show in Project · {}", item.path));
            tree.add_child(row, reveal);
        }
    }
    if !tiny {
        let note = line(tree, parent, "ProjectRefsNote", 21.0);
        let text = if compact { "Saved fields only · Runtime refs excluded" }
            else { "Saved asset fields only. Use Find References In Scene for unsaved edits. Runtime lookups are excluded." };
        label(tree, note, "ProjectRefsScope", text, pk::MUTED);
    }
    let footer = line(tree, parent, "ProjectRefsFooter", 31.0);
    let pages = rows.len().div_ceil(PAGE).max(1);
    if s.page > 0 { button(tree, state, footer, "ProjectRefsPrev", "Prev", false); }
    label(tree, footer, "ProjectRefsPage", &format!("{} / {pages}", s.page + 1), pk::TEXT);
    if s.page + 1 < pages { button(tree, state, footer, "ProjectRefsNext", "Next", false); }
    if s.ready().is_some() { button(tree, state, footer, "ProjectRefsCopy", "Copy", false); }
    button(tree, state, footer, "ProjectRefsClose", if s.from_trash { "Back" } else { "Close" }, false);
}
