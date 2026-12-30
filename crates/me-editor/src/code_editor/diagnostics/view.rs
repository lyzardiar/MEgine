use super::{Action, EditorState};
use crate::{kit, theme_ext::pk};
use me_ui::{FontKind, UiNodeId, UiTree, icons::lucide as ic};
use std::path::Path;

pub(crate) const HEIGHT: f32 = 44.0;

pub(crate) fn build(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, width: f32) {
    let mut check = state.code.diagnostics.borrow_mut();
    check.poll(&state.code.docs);
    let stale = check.changed;
    let row = kit::row(tree, "CodeTsSummary", 22.0, 4.0, [6.0; 2]);
    let title = match check.action {
        Action::Diagnostics => "Diagnostics", Action::Definition => "Definition", Action::References => "References", Action::Rename => "Rename preview",
    };
    let (summary, tint, current, count) = if stale { ("Source changed · Run the query again".into(), pk::WARN, None, 0) }
        else if let Some(Ok(report)) = &check.result {
            let current = report.diagnostics.get(check.selected);
            let count = report.diagnostics.len();
            let position = if count == 0 { String::new() } else { format!(" · {}/{}", check.selected + 1, count) };
            let (summary, tint) = if let Some(reason) = &report.limited { (format!("{reason}{position}"), pk::WARN) }
                else if check.action == Action::Diagnostics { (format!("JS/TS · {} error{}{position}", report.total, super::plural_suffix(report.total)), if report.total == 0 { pk::OK } else { pk::ERR }) }
                else if count == 0 { (format!("{title} · No project results"), pk::WARN) }
                else if check.action == Action::Rename { (format!("Rename{position} · {} file{}", report.versions.len(), super::plural_suffix(report.versions.len())), pk::WARN) }
                else if check.action == Action::Definition && check.can_jump() { (format!("Definition{position} · F12 to open"), pk::INFO) }
                else if check.action == Action::Definition { (format!("Definition{position} · Read only"), pk::MUTED) }
                else if report.total > count { (format!("{title}{position} · {} total", report.total), pk::INFO) }
                else { (format!("{title}{position}"), pk::INFO) };
            (summary, tint, current, count)
        } else if let Some(Err(error)) = &check.result { (error.clone(), pk::ERR, None, 0) }
        else { (format!("{title} · Querying project…"), pk::MUTED, None, 0) };
    let label = kit::text_grow(tree, "CodeTsSummary::label", &summary, 11.0, tint, FontKind::SansSemibold);
    tree.get_mut(label).unwrap().accessible_label = Some(summary);
    tree.add_child(row, label);
    if !stale && check.can_apply() {
        let apply = kit::text_btn(tree, state, "CodeRenameApply", None, if width < 360.0 { "Apply" } else { "Apply to tabs" }, false, 20.0, true, false, pk::WARN);
        tree.get_mut(apply).unwrap().accessible_label = Some("Confirm all rename edits in unsaved tabs".into());
        tree.add_child(row, apply);
    }
    for (id, glyph, hint, enabled) in [
        ("CodeTsPrev", ic::CHEVRON_UP, "Previous result", count > 0 && check.selected > 0),
        ("CodeTsNext", ic::CHEVRON_DOWN, "Next result", check.selected + 1 < count),
        ("CodeTsClose", ic::X, "Dismiss results without applying", true),
    ] {
        let button = kit::icon_btn(tree, state, id, glyph, 20.0, 12.0, false, if enabled { pk::HI } else { pk::MUTED });
        tree.get_mut(button).unwrap().accessible_label = Some(hint.into());
        tree.add_child(row, button);
    }
    tree.add_child(parent, row);
    let details = kit::row(tree, "CodeTsDetails", 22.0, 4.0, [6.0; 2]);
    if let Some(item) = current {
        let mut text = item.code.map_or_else(|| item.message.clone(), |code| format!("TS{code} · {}", item.message));
        if let (Some(path), Some(line)) = (&item.path, item.line) {
            let column = item.column.unwrap_or(1);
            if check.can_jump() {
                let file = Path::new(path).file_name().and_then(|name| name.to_str()).unwrap_or(path);
                let short = format!("{file}:{line}:{column}");
                let full = format!("{path}:{line}:{column}");
                let location = if kit::text_btn_width(&full, false, false) <= width * 0.5 { full }
                    else if kit::text_btn_width(&short, false, false) <= width * 0.5 { short }
                    else { text = format!("{text} · {file}"); format!("Go {line}:{column}") };
                let button = kit::text_btn(tree, state, "CodeTsJump", None, &location, false, 20.0, true, false, pk::INFO);
                tree.get_mut(button).unwrap().accessible_label = Some(format!("Jump to {path}:{line}:{column}"));
                tree.add_child(details, button);
            } else { text = format!("{path}:{line}:{column} · {text}"); }
        }
        let label = kit::text_grow(tree, "CodeTsDetails::message", &text, 11.0, tint, FontKind::Sans);
        tree.get_mut(label).unwrap().accessible_label = Some(text);
        tree.add_child(details, label);
    }
    tree.add_child(parent, details);
}
