//! PinK `CHAT` tab: empty-state brand mark or turn transcript (with tool-call status), session
//! drawer, context chips (real attachments) and the bottom composer
//! (`+` attach scene · mode · active planner · send / stop).

use crate::kit;
use crate::state::{EditorState, FocusedInput};
use crate::theme_ext::pk;
use me_agent::{AgentRunState, ToolCallStatus, TurnRole};
use me_ui::icons::lucide as ic;
use me_ui::{Align, FlexDir, FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind};

const COMPOSER_H: f32 = 96.0;

pub fn build_chat_panel(tree: &mut UiTree, state: &EditorState, w: f32, h: f32) -> UiNodeId {
    let body = tree.spawn(
        "AgentChatPanel",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Column, width: Some(w), height: Some(h), gap: 0.0, corner_radius: 0.0, clip_children: true, flex_shrink: 0.0, ..Default::default() },
    );
    let session = state.agent.sessions.active();

    if state.show_sessions_drawer {
        let drawer = tree.spawn(
            "AgentSessionsDrawer",
            WidgetKind::Panel,
            UiStyle { direction: FlexDir::Column, gap: 0.0, pad: Some([0.0, 2.0, 0.0, 6.0]), corner_radius: 0.0, flex_shrink: 0.0, ..Default::default() },
        );
        for sess in state.agent.sessions.sessions.iter().rev().take(6) {
            let id = format!("SessionSwitch_{}", sess.id);
            let active = sess.id == state.agent.sessions.active_id;
            let r = kit::row(tree, id.clone(), 24.0, 6.0, [12.0, 12.0]);
            let mut st = tree.get(r).unwrap().style;
            st.fill_color = if active { pk::SEL } else if state.hovered == id { pk::HOVER } else { pk::CLEAR };
            tree.set_style(r, st);
            tree.get_mut(r).unwrap().kind = WidgetKind::Button { label: String::new(), hovered: false, pressed: false };
            let i = kit::icon(tree, format!("{id}::ic"), ic::HISTORY, 13.0, pk::MUTED);
            tree.add_child(r, i);
            let title = if sess.title.is_empty() { "New chat" } else { sess.title.as_str() };
            let t = kit::text_grow(tree, format!("{id}::lbl"), title, 12.5, pk::TEXT, FontKind::Sans);
            tree.add_child(r, t);
            tree.add_child(drawer, r);
        }
        let l = kit::hline(tree, "AgentSessionsDrawer::line");
        tree.add_child(drawer, l);
        tree.add_child(body, drawer);
    }

    let msgs = kit::grow_col(tree, "AgentMessages", pk::CLEAR);
    if session.turns.is_empty() {
        let mut st = tree.get(msgs).unwrap().style;
        st.align_items = Some(Align::Center);
        st.justify = Some(Align::Center);
        st.gap = 10.0;
        tree.set_style(msgs, st);
        let mark = tree.spawn(
            "AgentBrandMark",
            WidgetKind::Label { text: "M".into(), font_size: 40.0 },
            UiStyle {
                width: Some(72.0),
                height: Some(72.0),
                corner_radius: 18.0,
                fill_color: pk::PINK,
                text_color: pk::WHITE,
                font: FontKind::SansSemibold,
                text_align: TextAlign::Center,
                flex_shrink: 0.0,
                ..Default::default()
            },
        );
        tree.add_child(msgs, mark);
        let t = kit::text(tree, "AgentBrandTitle", "MEngine Agent", 22.0, pk::PINK, FontKind::SansSemibold, None);
        tree.add_child(msgs, t);
    } else {
        let mut st = tree.get(msgs).unwrap().style;
        st.justify = Some(Align::End);
        st.gap = 12.0;
        st.pad = Some([14.0, 10.0, 14.0, 10.0]);
        tree.set_style(msgs, st);
        let text_w = (w - 28.0).max(80.0);
        for turn in session.turns.iter().rev().take(8).rev() {
            let (who, color) = match turn.role {
                TurnRole::User => ("You", pk::HI),
                TurnRole::Steer => ("You · queued", pk::MUTED),
                TurnRole::Assistant => ("Agent", pk::PINK),
                TurnRole::System => ("System", pk::MUTED),
            };
            let card = tree.spawn(
                format!("Turn_{}", turn.id),
                WidgetKind::Panel,
                UiStyle { direction: FlexDir::Column, gap: 4.0, corner_radius: 0.0, flex_shrink: 0.0, ..Default::default() },
            );
            let r = kit::text(tree, format!("Turn_{}::who", turn.id), who, 11.5, color, FontKind::SansSemibold, None);
            tree.add_child(card, r);
            let lines = (kit::measure(&turn.content, 12.5, FontKind::Sans) / text_w).ceil().clamp(1.0, 12.0);
            let msg = tree.spawn(
                format!("Turn_{}::msg", turn.id),
                WidgetKind::Label { text: turn.content.clone(), font_size: 12.5 },
                UiStyle { width: Some(text_w), height: Some(lines * 17.5 + 2.0), text_color: pk::TEXT, text_align: TextAlign::Left, flex_shrink: 0.0, ..Default::default() },
            );
            tree.add_child(card, msg);
            for tc in turn.tool_calls.iter().take(4) {
                let (g, c) = match tc.status {
                    ToolCallStatus::Succeeded => (ic::CHECK, pk::OK),
                    ToolCallStatus::Denied => (ic::SHIELD_CHECK, pk::WARN),
                    ToolCallStatus::Failed => (ic::CIRCLE_X, pk::ERR),
                    _ => (ic::ACTIVITY, pk::MUTED),
                };
                let tr = kit::row(tree, format!("ToolCall_{}", tc.call_id), 20.0, 6.0, [2.0, 0.0]);
                let i = kit::icon(tree, format!("ToolCall_{}::ic", tc.call_id), g, 12.0, c);
                tree.add_child(tr, i);
                let t = kit::text_grow(tree, format!("ToolCall_{}::lbl", tc.call_id), &format!("{}  ·  {:.1} ms", tc.tool_name, tc.duration_ms), 11.5, pk::MUTED, FontKind::Mono);
                tree.add_child(tr, t);
                tree.add_child(card, tr);
            }
            tree.add_child(msgs, card);
        }
    }
    tree.add_child(body, msgs);

    // Context chips (only real attachments).
    if !session.attachments.is_empty() {
        let chips = kit::row(tree, "AgentContextRow", 28.0, 6.0, [10.0, 10.0]);
        for (idx, att) in session.attachments.iter().take(4).enumerate() {
            let id = format!("AgentChip_{idx}");
            let label = att.chip_label();
            let cw = 34.0 + kit::measure(&label, 11.5, FontKind::Sans);
            let chip = tree.spawn(
                id.clone(),
                WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
                UiStyle {
                    direction: FlexDir::Row,
                    width: Some(cw.min(w * 0.45)),
                    height: Some(22.0),
                    gap: 4.0,
                    pad: Some([8.0, 0.0, 6.0, 0.0]),
                    corner_radius: 4.0,
                    border_width: 1.0,
                    border_color: pk::INPUT_BORDER,
                    fill_color: if state.hovered == id { pk::HOVER } else { pk::COMPOSER },
                    align_items: Some(Align::Center),
                    flex_shrink: 1.0,
                    ..Default::default()
                },
            );
            let t = kit::text_grow(tree, format!("{id}::lbl"), &label, 11.5, pk::TEXT, FontKind::Sans);
            tree.add_child(chip, t);
            let x = kit::icon(tree, format!("{id}::x"), ic::X, 11.0, pk::MUTED);
            tree.add_child(chip, x);
            tree.add_child(chips, chip);
        }
        tree.add_child(body, chips);
    }

    // Composer.
    let wrap = tree.spawn(
        "AgentComposerWrap",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Column, height: Some(COMPOSER_H + 12.0), pad: Some([10.0, 2.0, 10.0, 10.0]), corner_radius: 0.0, flex_shrink: 0.0, ..Default::default() },
    );
    let focused = state.focused_input == FocusedInput::AgentPrompt;
    let card = tree.spawn(
        "AgentComposerCard",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            flex_grow: 1.0,
            gap: 4.0,
            pad: Some([4.0, 4.0, 8.0, 6.0]),
            corner_radius: 8.0,
            border_width: 1.0,
            border_color: if focused { pk::PINK } else { pk::INPUT_BORDER },
            fill_color: pk::COMPOSER,
            ..Default::default()
        },
    );
    let input = tree.spawn(
        "AgentPromptInput",
        WidgetKind::TextInput {
            value: state.agent_draft.clone(),
            placeholder: "Describe what to build".into(),
            focused,
            ime_preedit: if focused { state.ime_preedit.clone() } else { String::new() },
        },
        UiStyle { flex_grow: 1.0, corner_radius: 4.0, text_color: pk::HI, text_align: TextAlign::Left, font_size: 13.0, pad: Some([8.0, 0.0, 8.0, 0.0]), ..Default::default() },
    );
    tree.add_child(card, input);
    let bar = kit::row(tree, "AgentComposerBar", 26.0, 6.0, [2.0, 0.0]);
    let att = kit::icon_btn(tree, state, "AgentAttachBtn", ic::PLUS, 24.0, 14.0, false, pk::TEXT);
    tree.add_child(bar, att);
    let mode = kit::text_btn(tree, state, "AgentModeBtn", Some(ic::AT_SIGN), session.mode.label(), false, 24.0, false, false, pk::TEXT);
    tree.add_child(bar, mode);
    // The native runner installs BuiltInEnginePlanner. Provider descriptors alone cannot switch it.
    let model = kit::text(tree, "AgentPlanner", "Built-in", 11.5, pk::MUTED, FontKind::Sans, Some(46.0));
    tree.add_child(bar, model);
    let sp = kit::spacer(tree, "AgentComposerBar::sp");
    tree.add_child(bar, sp);
    let running = state.agent.run_state == AgentRunState::Running;
    let can_send = running || !state.agent_draft.trim().is_empty();
    let send = kit::icon_btn(
        tree,
        state,
        "AgentSendBtn",
        if running { ic::SQUARE } else { ic::SEND_HORIZONTAL },
        26.0,
        15.0,
        false,
        if running { pk::PINK } else if can_send { pk::HI } else { pk::DIM },
    );
    tree.add_child(bar, send);
    tree.add_child(card, bar);
    tree.add_child(wrap, card);
    tree.add_child(body, wrap);
    body
}
