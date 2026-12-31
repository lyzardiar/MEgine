//! Inline Prefab Apply confirmation inside the Inspector's override popup.

use super::{apply::{self, CANCEL, CONFIRM, FEEDBACK, Phase, RESCAN, RETRY, REVIEW, Session}, button, fields::title};
use crate::{kit, state::EditorState, theme_ext::pk};
use me_app::App;
use me_scene::prefab_diff::PrefabDifferenceKind;
use me_ui::{FontKind, UiNodeId, UiRect, UiStyle, UiTree, WidgetKind};

const ROW: f32 = 17.0;

pub(super) fn wrap(text: &str, width: f32) -> Vec<String> {
    let mut result = Vec::new();
    for paragraph in text.lines() {
        wrap_parts(&mut result, paragraph.split_whitespace(), " ", width);
    }
    result
}

fn wrap_path(path: &str, width: f32) -> Vec<String> {
    let mut result = Vec::new();
    wrap_parts(&mut result, path.split_inclusive(['/', '\\']), "", width);
    result
}

fn wrap_parts<'a>(result: &mut Vec<String>, parts: impl Iterator<Item = &'a str>, separator: &str, width: f32) {
    let fits = |s: &str| kit::measure(s, 11.0, FontKind::Sans) <= width - 2.0;
    let mut line = String::new();
    for part in parts {
        if !line.is_empty() {
            let candidate = format!("{line}{separator}{part}");
            if fits(&candidate) { line = candidate; continue; }
            result.push(std::mem::take(&mut line));
        }
        if fits(part) { line.push_str(part); continue; }
        for ch in part.chars() {
            line.push(ch);
            if line.len() > ch.len_utf8() && !fits(&line) {
                line.pop();
                result.push(std::mem::take(&mut line));
                line.push(ch);
            }
        }
    }
    if !line.is_empty() { result.push(line); }
}

#[test]
fn prefab_apply_paths_prefer_folders_and_preserve_filenames_that_fit() {
    for name in ["BannerUnit.prefab.ron", "Banner  Variant.prefab.ron"] {
        let width = kit::measure(name, 11.0, FontKind::Sans) + 2.0;
        let path = format!("assets/{}\\Prefabs/{name}", "长目录".repeat(12));
        let lines = wrap_path(&path, width);
        assert_eq!(lines.concat(), path);
        assert_eq!(lines.last().unwrap(), name);
        assert!(lines.iter().all(|s| kit::measure(s, 11.0, FontKind::Sans) <= width - 2.0));
    }
}

pub(super) fn text(tree: &mut UiTree, parent: UiNodeId, id: &str, value: &str, color: [f32; 4], width: f32) -> UiNodeId {
    let label = kit::text(tree, id, value, 11.0, color, FontKind::Sans, Some(width));
    tree.set_style(label, UiStyle { height: Some(ROW), flex_shrink: 0.0, ellipsis: false, ..tree.get(label).unwrap().style });
    tree.add_child(parent, label);
    label
}

fn details(app: &App, session: &Session, width: f32) -> Vec<(String, [f32; 4])> {
    let mut details = Vec::new();
    let mut append = |lines: Vec<String>, color| details.extend(lines.into_iter().map(|text| (text, color)));
    append(wrap(if session.writes_nested_parent() { "Write target P · Ctrl+C to copy" } else { "Write target · Ctrl+C to copy" }, width), pk::MUTED);
    append(wrap_path(&session.source.path, width), pk::HI);
    if let Some((id, name, child)) = &session.nested {
        append(wrap(&format!("{name} · Position #{id}"), width), pk::HI);
        append(wrap("Inherited source C", width), pk::MUTED);
        append(wrap_path(&child.path, width), pk::HI);
    } else if let Some(preview) = &session.preview {
        for (id, child) in preview.nested_positions() {
            append(wrap(&format!("Position #{id} · Inherited source C"), width), pk::MUTED);
            append(wrap_path(&child.path, width), pk::HI);
        }
    }
    if let Some(base) = &session.base {
        append(wrap("Base path", width), pk::MUTED);
        append(wrap_path(&base.path, width), pk::HI);
    }
    let mut line = |text: &str, color| append(wrap(text, width), color);
    let target = session.target_name(app);
    let target_kind = if session.is_variant_revert() { "Variant" } else { "Instance" };
    line(&format!("{target_kind} · {target}"), pk::MUTED);
    match &session.phase {
        Phase::WriteFailed(reason) | Phase::RefreshFailed(reason) => line(reason, pk::WARN),
        Phase::Review(reason) if !reason.is_empty() => line(reason, pk::WARN),
        _ => {}
    }
    if let Some(preview) = &session.preview {
        let action = if session.is_variant_revert() { "clear" } else { "write" };
        line(&format!("{} overrides to {action}", preview.items().len()), pk::HI);
        let mut group = None;
        for item in preview.items() {
            let component = item.field.inspector_component();
            if group != Some((item.source_entity_id, component)) {
                group = Some((item.source_entity_id, component));
                let component = component.map(title).unwrap_or_else(|| "Object".into());
                let position = item.nested_position.filter(|_| session.nested.is_none()).map_or_else(String::new, |id| format!(" · Position #{id}"));
                line(&format!("{} · {} · #{}{position}", item.member_name, component, item.source_entity_id), pk::PREFAB_BLUE);
            }
            let field = title(item.field.as_str());
            let change = match item.kind {
                PrefabDifferenceKind::AddedComponent => format!("Add {field}"),
                PrefabDifferenceKind::RemovedComponent => format!("Remove {field}"),
                _ => {
                    let before = item.before.as_ref().map_or("—", |value| value.as_ron());
                    let after = item.after.as_ref().map_or("—", |value| value.as_ron());
                    format!("{field}\n{before} → {after}")
                }
            };
            line(&change, pk::TEXT);
            if preview.is_variant() && !session.is_variant_revert() {
                let base_value = item.base_value.as_ref().map_or("—", |value| value.as_ron());
                line(&format!("Base value · {base_value}"), pk::MUTED);
            } else if item.nested_position.is_some() && session.nested.is_none() {
                let inherited = item.base_value.as_ref().map_or("—", |value| value.as_ron());
                line(&format!("Inherited value · {inherited}"), pk::MUTED);
            }
        }
        for kept in preview.kept() { line(&format!("Kept on instance · {kept}"), pk::MUTED); }
        if preview.is_variant() { line("Kept · Base asset and other variant branches", pk::MUTED); }
        let impact = preview.impact();
        let instances = if session.is_variant_revert() { "instances" } else { "other instances" };
        line(&format!("{} {instances} update · {} retain local overrides", impact.updated_siblings, impact.siblings_with_retained_overrides), pk::HI);
        for (entity, key) in &impact.removed_sibling_overrides {
            line(&format!("Removed on member #{entity} · {}", title(key)), pk::WARN);
        }
        let checked = preview.guarded_sources().count();
        if preview.involves_nested_sources() || checked > 2 {
            line(&format!("Only the target is written · {checked} sources checked"), pk::MUTED);
        }
        if preview.is_variant() || preview.involves_nested_sources() {
            line(&format!("{} linked instances in this scene", preview.affected_instances().len()), pk::HI);
            for (id, name) in preview.affected_instances() { line(&format!("{name} · #{id}"), pk::TEXT); }
        }
    }
    line("Other instances in this scene inherit changes on fields they haven’t overridden. Other scenes use the updated source.", pk::MUTED);
    details
}

pub(super) fn attach(tree: &mut UiTree, root: UiNodeId, app: &App, state: &EditorState, session: &Session, width: f32, x: f32, banner: UiRect, window_height: f32) {
    let inner = (width - 12.0).max(1.0);
    let submit = if session.is_variant_revert() { "Revert to Base" } else if session.base.is_some() { "Apply to Variant" }
        else if session.writes_nested_parent() { "Apply to P" } else { "Apply to Prefab" };
    let (feedback, color, recover) = match &session.phase {
        Phase::Ready => (None, pk::HI, Some((CONFIRM, submit))),
        Phase::Writing => (Some(if session.is_variant_revert() { "Reverting…".into() } else { "Applying…".into() }), pk::MUTED, Some((CONFIRM, submit))),
        Phase::WriteFailed(_) => {
            let file = session.source.path.rsplit('/').next().unwrap_or(&session.source.path);
            (Some(format!("Couldn’t write {file}")), pk::ERR, Some((RETRY, "Retry")))
        }
        Phase::Review(_) => (Some("Prefab or overrides changed".into()), pk::WARN, Some((REVIEW, "Review Changes"))),
        Phase::RefreshFailed(_) => (Some("Prefab saved. Scene refresh failed.".into()), pk::WARN, Some((RESCAN, "Re-scan"))),
    };
    let is_writing = matches!(session.phase, Phase::Writing);
    let mut actions = vec![(CANCEL, "Cancel")];
    if let Some(recover) = recover { actions.push(recover); }
    if matches!(session.phase, Phase::Review(_)) && session.preview.is_none() { actions.push((RESCAN, "Re-scan")); }
    let narrow = width < 228.0 || actions.len() > 2;
    *state.prefab_ui.apply.actions.borrow_mut() = if is_writing || state.is_playing { Vec::new() } else { actions.iter().map(|(id, _)| *id).collect() };
    let feedback_lines = feedback.as_deref().map(|s| wrap(s, inner)).unwrap_or_default();
    let feedback_height = feedback_lines.len().min(3) as f32 * ROW;
    let action_rows = if narrow { actions.len() } else { 1 };
    let fixed_height = 10.0 + 23.0 + 1.0 + feedback_height + (action_rows as f32 * 24.0) + ((action_rows - 1) as f32 * 4.0) + 12.0;
    let max_height = (window_height - 8.0).min(550.0);
    let lines = details(app, session, (inner - 4.0).max(1.0));
    let capacity = (((max_height - fixed_height).max(ROW) / ROW).floor() as usize).min(lines.len()).max(1);
    let max_scroll = lines.len().saturating_sub(capacity);
    state.prefab_ui.apply.scroll_max.set(max_scroll);
    let offset = state.prefab_ui.apply.scroll.get().min(max_scroll);
    state.prefab_ui.apply.scroll.set(offset);
    let height = fixed_height + capacity as f32 * ROW;
    let y = (banner.y + banner.height).clamp(4.0, (window_height - height - 4.0).max(4.0));
    let card = tree.spawn("PrefabOverridesPopup", WidgetKind::Panel, UiStyle {
        width: Some(width), height: Some(height), absolute_pos: Some([x, y]), fill_color: pk::POPOVER, border_color: pk::FLOAT_BORDER,
        border_width: 1.0, corner_radius: 0.0, popup: true, clip_children: true, ..Default::default()
    });
    tree.add_child(root, card);
    let confirm = tree.spawn("PrefabApplyConfirm", WidgetKind::Panel, UiStyle {
        width: Some(inner), height: Some(height - 10.0), absolute_pos: Some([6.0, 5.0]), gap: 3.0, corner_radius: 0.0, ..Default::default()
    });
    tree.add_child(card, confirm);
    text(tree, confirm, "PrefabApplyConfirm::title", session.title(), pk::HI, inner);
    let divider = kit::hline(tree, "PrefabApplyConfirm::divider");
    tree.add_child(confirm, divider);
    if !feedback_lines.is_empty() {
        let focused = state.prefab_ui.keyboard.as_deref() == Some(FEEDBACK);
        let summary = tree.spawn(FEEDBACK, WidgetKind::Panel, UiStyle {
            height: Some(feedback_height), border_width: f32::from(focused), border_color: pk::PINK, flex_shrink: 0.0,
            corner_radius: 0.0, ..Default::default()
        });
        tree.add_child(confirm, summary);
        for (index, value) in feedback_lines.iter().take(3).enumerate() { text(tree, summary, &format!("{FEEDBACK}::{index}"), value, color, inner); }
    }
    let view = tree.spawn("PrefabApplyDetails", WidgetKind::Panel, UiStyle {
        height: Some(capacity as f32 * ROW), clip_children: true, flex_shrink: 0.0, corner_radius: 0.0, ..Default::default()
    });
    tree.add_child(confirm, view);
    for (index, (value, color)) in lines.iter().enumerate().skip(offset).take(capacity) {
        text(tree, view, &format!("PrefabApplyDetails::line{index}"), value, *color, inner - 4.0);
    }
    if max_scroll > 0 {
        let track = capacity as f32 * ROW;
        let thumb = (track * capacity as f32 / lines.len() as f32).clamp(5.0, track);
        let top = (track - thumb) * offset as f32 / max_scroll as f32;
        let thumb = tree.spawn("PrefabApplyDetails::thumb", WidgetKind::Panel, UiStyle {
            absolute_pos: Some([inner - 2.0, top]), width: Some(2.0), height: Some(thumb),
            fill_color: pk::FLOAT_BORDER, corner_radius: 0.0, hit_test_transparent: true, ..Default::default()
        });
        tree.add_child(view, thumb);
    }
    let wrap = if narrow { 1 } else { actions.len() };
    for (row_index, group) in actions.chunks(wrap).enumerate() {
        let row = kit::row(tree, format!("PrefabApplyConfirm::actions{row_index}"), 24.0, 4.0, [0.0; 2]);
        tree.add_child(confirm, row);
        let button_width = (inner - 4.0 * (group.len() - 1) as f32) / group.len() as f32;
        for &(id, name) in group {
            let control = button(tree, state, row, id, name, None, [button_width, 24.0], !is_writing && !state.is_playing, id == apply::CONFIRM);
            if state.prefab_ui.keyboard.as_deref() == Some(id) {
                let style = tree.get(control).expect("confirmation action").style;
                tree.set_style(control, UiStyle { border_color: pk::PINK, ..style });
            }
        }
    }
}
