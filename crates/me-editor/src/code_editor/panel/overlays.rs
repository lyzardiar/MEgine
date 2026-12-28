use me_ui::{Align, FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind, icons::lucide as ic};

use super::{BORDER, Document, EditorState, LINE, hex, kit, pk};

const OPTION: f32 = 23.0;

#[allow(clippy::too_many_arguments)]
pub(super) fn completion(tree: &mut UiTree, root: UiNodeId, state: &EditorState, w: f32, offset: f32, body_h: f32, x: f32, y: f32) {
    let code = &state.code;
    let choice = code.choice.min(code.items.len() - 1);
    let detail = &code.items[choice].detail;
    let width = (w - 10.0).clamp(1.0, 390.0);
    let detail_h = (kit::wrapped_text_height(detail, 11.0, FontKind::Sans, (width - 18.0).max(1.0)) + 8.0).clamp(23.0, 49.0);
    let above = (y - 3.0).max(0.0);
    let below = (body_h - y - LINE - 3.0).max(0.0);
    let target = code.items.len().min(7) as f32 * OPTION + detail_h;
    let down = below >= target || below >= above;
    let room = if down { below } else { above };
    let count = (((room - detail_h) / OPTION).floor() as usize).clamp(1, code.items.len().min(7));
    let height = count as f32 * OPTION + detail_h;
    if height > body_h || width < 70.0 { return; }
    let first = choice.saturating_sub(count / 2).min(code.items.len() - count);
    let x = x.clamp(5.0, (w - width - 5.0).max(5.0));
    let y = if down { y + LINE + 3.0 } else { y - height - 3.0 };
    let popup = tree.spawn("CodeCompletion", WidgetKind::Panel, UiStyle {
        absolute_pos: Some([x, offset + y.clamp(0.0, body_h - height)]), width: Some(width), height: Some(height),
        fill_color: hex(0x353536), border_width: 1.0, border_color: hex(0x4F4F50), corner_radius: 4.0,
        gap: 0.0, clip_children: true, popup: true, ..Default::default()
    });
    for i in first..first + count {
        let item = &code.items[i];
        let id = format!("CodeCompletion_{i}");
        let row = kit::row(tree, &id, OPTION, 5.0, [7.0; 2]);
        let node = tree.get_mut(row).unwrap();
        node.kind = WidgetKind::Button { label: String::new(), hovered: false, pressed: false };
        node.accessible_label = Some(format!("{} · {}", item.label, item.detail));
        node.style.fill_color = if i == choice { pk::SEL } else if state.hovered == id { pk::HOVER } else { pk::CLEAR };
        let icon = kit::icon(tree, format!("{id}::icon"), ic::FILE_CODE_2, 11.0, if i == choice { pk::HI } else { pk::IC_CANVAS });
        tree.add_child(row, icon);
        let label = kit::text_grow(tree, format!("{id}::label"), &item.label, 12.0, pk::HI, FontKind::Mono);
        tree.add_child(row, label);
        tree.add_child(popup, row);
    }
    let rule = kit::hline(tree, "CodeCompletion::divider");
    tree.add_child(popup, rule);
    let detail = tree.spawn("CodeCompletion::detail", WidgetKind::Label { text: detail.clone(), font_size: 11.0 }, UiStyle {
        height: Some(detail_h - 1.0), width: Some(width), flex_shrink: 0.0, fill_color: hex(0x2A2A2B), corner_radius: 0.0,
        text_align: TextAlign::Left, text_color: pk::MUTED, pad: Some([8.0, 0.0, 8.0, 0.0]), ..Default::default()
    });
    tree.add_child(popup, detail);
    tree.add_child(root, popup);
}

pub(super) fn confirm(tree: &mut UiTree, root: UiNodeId, state: &EditorState, doc: &Document, w: f32, h: f32) {
    let shade = tree.spawn("CodeConfirm", WidgetKind::Panel, UiStyle {
        absolute_pos: Some([0.0, 0.0]), width: Some(w), height: Some(h), align_items: Some(Align::Center), justify: Some(Align::Center),
        fill_color: [0.0, 0.0, 0.0, 0.64], corner_radius: 0.0, clip_children: true, popup: true, ..Default::default()
    });
    let width = (w - 18.0).clamp(1.0, 434.0);
    let compact = width < 310.0;
    let pad = if compact { 8.0 } else { 16.0 };
    let card = tree.spawn("CodeConfirm::card", WidgetKind::Panel, UiStyle {
        width: Some(width), fill_color: hex(0x343435), border_width: 1.0, border_color: BORDER, corner_radius: 5.0, gap: 8.0,
        pad: Some([pad, 10.0, pad, 10.0]), clip_children: true, ..Default::default()
    });
    let header = kit::row(tree, "CodeConfirm::header", 24.0, 5.0, [0.0; 2]);
    let icon = kit::icon(tree, "CodeConfirm::icon", ic::TRIANGLE_ALERT, 15.0, pk::WARN);
    tree.add_child(header, icon);
    let title = kit::text_grow(tree, "CodeConfirm::title", "Unsaved changes", 14.0, pk::HI, FontKind::Sans);
    tree.add_child(header, title);
    tree.add_child(card, header);
    let filename = kit::text(tree, "CodeConfirm::file", &doc.name, 12.0, pk::TEXT, FontKind::Mono, Some((width - 2.0 * pad).max(1.0)));
    tree.add_child(card, filename);
    let reloading = state.code.reload;
    let status = &state.code.status;
    let message = if !status.is_empty() { status } else if reloading { "Reloading from disk will discard your edits." } else { "Save your changes before closing this file?" };
    let message_h = (kit::wrapped_text_height(message, 12.0, FontKind::Sans, (width - 2.0 * pad - 2.0).max(1.0)) + 2.0).clamp(20.0, 54.0);
    let question = tree.spawn("CodeConfirm::question", WidgetKind::Label { text: message.into(), font_size: 12.0 }, UiStyle {
        height: Some(message_h), flex_shrink: 0.0, text_color: if status.is_empty() { pk::MUTED } else { pk::WARN }, text_align: TextAlign::Left, ..Default::default()
    });
    tree.add_child(card, question);
    let actions = kit::row(tree, "CodeConfirm::actions", 26.0, 4.0, [0.0; 2]);
    let spacer = kit::spacer(tree, "CodeConfirm::space");
    tree.add_child(actions, spacer);
    let mut buttons = [("CodeCancel", "Cancel"), ("CodeDiscard", "Discard"), ("CodeSave", "Save and Close")];
    if reloading { buttons[1].1 = "Reload"; } else if compact { buttons[2].1 = "Save"; }
    for (id, label) in buttons.into_iter().take(if reloading { 2 } else { 3 }) {
        let active = id == "CodeSave";
        let btn = kit::text_btn(tree, state, id, None, label, false, 24.0, true, active, pk::HI);
        tree.get_mut(btn).unwrap().accessible_label = Some(label.into());
        tree.add_child(actions, btn);
    }
    tree.add_child(card, actions);
    tree.add_child(shade, card);
    tree.add_child(root, shade);
}
