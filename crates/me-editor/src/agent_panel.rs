//! VS Code-style AI Agent Chat Panel built 100% on `me-ui` (referencing Figure 1):
//! - Top header bar: `Chat` tab + `+` (New Chat) / History / `...` / Maximize / Close
//! - Empty center state: `Build with Agent` + `AI responses may be inaccurate` + quick prompts
//! - Active session conversation view with tool-call status pills + 1-click Turn Undo checkpoint
//! - Bottom composer card:
//!   1. Mid-task steering tip / live FIFO queue strip
//!   2. Context attachment chips (`+`, `[RS] main.rs`, `[ENT] HeroSphere`, ...)
//!   3. Multi-line prompt input (`Chat with Copilot`)
//!   4. Bottom bar: `+` | `</> Agent` (mode cycle) | Model picker | Quick-cmd | `^` Send / Stop

use crate::state::EditorState;
use me_agent::{AgentRunState, ToolCallStatus, TurnRole};
use me_ui::{FlexDir, UiNodeId, UiStyle, UiTree, WidgetKind};

const BG_CHAT: [f32; 4] = [0.094, 0.098, 0.106, 1.0]; // #18191b VS Code dark panel
const BG_COMPOSER: [f32; 4] = [0.118, 0.125, 0.141, 1.0];
const BG_TIP: [f32; 4] = [0.135, 0.142, 0.162, 1.0];
const BG_CHIP: [f32; 4] = [0.16, 0.17, 0.195, 1.0];
const BORDER_SUBTLE: [f32; 4] = [0.22, 0.235, 0.265, 1.0];
const TEXT_PRIMARY: [f32; 4] = [0.92, 0.94, 0.97, 1.0];
const TEXT_MUTED: [f32; 4] = [0.56, 0.60, 0.67, 1.0];
const ACCENT_BLUE: [f32; 4] = [0.24, 0.54, 0.96, 1.0];

fn pill_style(w: f32, h: f32, fill: [f32; 4], text: [f32; 4]) -> UiStyle {
    UiStyle {
        width: Some(w),
        height: Some(h),
        corner_radius: 5.0,
        border_width: 1.0,
        fill_color: fill,
        border_color: BORDER_SUBTLE,
        text_color: text,
        ..Default::default()
    }
}

pub fn build_agent_panel(
    tree: &mut UiTree,
    state: &EditorState,
    width: f32,
    height: f32,
) -> UiNodeId {
    let panel = tree.spawn(
        "AgentChatPanel",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(width),
            height: Some(height),
            padding: 8.0,
            gap: 6.0,
            corner_radius: 8.0,
            border_width: 1.0,
            shadow_blur: 6.0,
            fill_color: BG_CHAT,
            border_color: BORDER_SUBTLE,
            clip_children: true,
            ..Default::default()
        },
    );
    let inner_w = (width - 16.0).max(160.0);

    // 1. Header Bar (`Chat` tab + right action icons: +, Hist, ..., [], X)
    let header = tree.spawn(
        "AgentHeader",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Row,
            width: Some(inner_w),
            height: Some(30.0),
            gap: 4.0,
            border_width: 0.0,
            ..Default::default()
        },
    );
    let chat_tab = tree.spawn(
        "AgentChatTab",
        WidgetKind::Button {
            label: "Chat".into(),
            hovered: false,
            pressed: false,
        },
        UiStyle {
            width: Some(58.0),
            height: Some(26.0),
            corner_radius: 5.0,
            border_width: 1.0,
            fill_color: BG_COMPOSER,
            border_color: BORDER_SUBTLE,
            text_color: TEXT_PRIMARY,
            ..Default::default()
        },
    );
    tree.add_child(header, chat_tab);

    let spacer_w = (inner_w - 58.0 - 160.0).max(8.0);
    let spacer = tree.spawn(
        "AgentHeaderSpacer",
        WidgetKind::Panel,
        UiStyle {
            width: Some(spacer_w),
            height: Some(26.0),
            ..Default::default()
        },
    );
    tree.add_child(header, spacer);

    let sess_count = state.agent.sessions.sessions.len();
    for (name, label, w) in [
        ("AgentNewChatBtn", "+", 26.0),
        ("AgentHistoryBtn", &format!("H:{sess_count}") as &str, 38.0),
        ("AgentMenuBtn", "...", 28.0),
        ("AgentMaxBtn", "[]", 26.0),
        ("AgentCloseBtn", "x", 26.0),
    ] {
        let btn = tree.spawn(
            name,
            WidgetKind::Button {
                label: label.to_string(),
                hovered: false,
                pressed: false,
            },
            UiStyle {
                width: Some(w),
                height: Some(24.0),
                corner_radius: 4.0,
                border_width: 1.0,
                fill_color: BG_CHIP,
                border_color: BORDER_SUBTLE,
                text_color: TEXT_MUTED,
                ..Default::default()
            },
        );
        tree.add_child(header, btn);
    }
    tree.add_child(panel, header);

    // Optional Session History Drawer
    let mut drawer_h = 0.0f32;
    if state.show_sessions_drawer {
        let count = state.agent.sessions.sessions.len().min(4);
        drawer_h = 28.0 + count as f32 * 26.0;
        let drawer = tree.spawn(
            "AgentSessionsDrawer",
            WidgetKind::Panel,
            UiStyle {
                direction: FlexDir::Column,
                width: Some(inner_w),
                height: Some(drawer_h),
                padding: 6.0,
                gap: 4.0,
                corner_radius: 6.0,
                border_width: 1.0,
                fill_color: BG_COMPOSER,
                border_color: BORDER_SUBTLE,
                ..Default::default()
            },
        );
        let title = tree.spawn(
            "SessionsHeader",
            WidgetKind::Label {
                text: "Recent Sessions".into(),
                font_size: 11.5,
            },
            UiStyle {
                width: Some(inner_w - 12.0),
                height: Some(16.0),
                text_color: TEXT_MUTED,
                ..Default::default()
            },
        );
        tree.add_child(drawer, title);
        for sess in state.agent.sessions.sessions.iter().take(4) {
            let is_active = sess.id == state.agent.sessions.active_id;
            let row = tree.spawn(
                format!("SessionSwitch_{}", sess.id),
                WidgetKind::Button {
                    label: format!("[{}] {}", sess.mode.label(), sess.title),
                    hovered: false,
                    pressed: false,
                },
                UiStyle {
                    width: Some(inner_w - 12.0),
                    height: Some(22.0),
                    corner_radius: 4.0,
                    border_width: if is_active { 1.0 } else { 0.0 },
                    fill_color: if is_active { [0.16, 0.24, 0.36, 1.0] } else { BG_CHIP },
                    border_color: ACCENT_BLUE,
                    text_color: TEXT_PRIMARY,
                    ..Default::default()
                },
            );
            tree.add_child(drawer, row);
        }
        tree.add_child(panel, drawer);
    }

    // 2. Center Body Area (Empty state "Build with Agent" OR Turn Conversation + Tool Cards)
    let composer_h = 152.0;
    let body_h = (height - 16.0 - 30.0 - drawer_h - composer_h - 18.0).max(120.0);
    let body = tree.spawn(
        "AgentBody",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(inner_w),
            height: Some(body_h),
            padding: 8.0,
            gap: 8.0,
            clip_children: true,
            ..Default::default()
        },
    );

    let session = state.agent.sessions.active();
    if session.turns.is_empty() {
        let top_pad = ((body_h - 170.0) * 0.42).max(12.0);
        let pad = tree.spawn(
            "AgentEmptyPad",
            WidgetKind::Panel,
            UiStyle {
                width: Some(inner_w - 16.0),
                height: Some(top_pad),
                ..Default::default()
            },
        );
        tree.add_child(body, pad);

        let icon_row = tree.spawn(
            "AgentIconRow",
            WidgetKind::Panel,
            UiStyle {
                direction: FlexDir::Row,
                width: Some(inner_w - 16.0),
                height: Some(36.0),
                ..Default::default()
            },
        );
        let left_s = tree.spawn(
            "AgentIconPadL",
            WidgetKind::Panel,
            UiStyle {
                width: Some(((inner_w - 16.0) * 0.5 - 22.0).max(4.0)),
                height: Some(36.0),
                ..Default::default()
            },
        );
        let icon_box = tree.spawn(
            "AgentSparkIcon",
            WidgetKind::Button {
                label: "AI".into(),
                hovered: false,
                pressed: false,
            },
            UiStyle {
                width: Some(44.0),
                height: Some(34.0),
                corner_radius: 8.0,
                border_width: 1.5,
                fill_color: BG_COMPOSER,
                border_color: [0.34, 0.40, 0.52, 1.0],
                text_color: TEXT_PRIMARY,
                ..Default::default()
            },
        );
        tree.add_child(icon_row, left_s);
        tree.add_child(icon_row, icon_box);
        tree.add_child(body, icon_row);

        let hero_title = tree.spawn(
            "AgentHeroTitle",
            WidgetKind::Button {
                label: "Build with Agent".into(),
                hovered: false,
                pressed: false,
            },
            UiStyle {
                width: Some(inner_w - 16.0),
                height: Some(26.0),
                text_color: TEXT_PRIMARY,
                ..Default::default()
            },
        );
        tree.add_child(body, hero_title);

        let hero_sub = tree.spawn(
            "AgentHeroSubtitle",
            WidgetKind::Button {
                label: "AI responses may be inaccurate".into(),
                hovered: false,
                pressed: false,
            },
            UiStyle {
                width: Some(inner_w - 16.0),
                height: Some(20.0),
                text_color: TEXT_MUTED,
                ..Default::default()
            },
        );
        tree.add_child(body, hero_sub);

        for (id, text) in [
            ("StarterBtn_Spawn", "/spawn red cube & ground snap"),
            ("StarterBtn_Perf", "/perf inspect scene & frame stats"),
            ("StarterBtn_Capture", "/capture deterministic Lit frame"),
        ] {
            let chip = tree.spawn(
                id,
                WidgetKind::Button {
                    label: text.into(),
                    hovered: false,
                    pressed: false,
                },
                UiStyle {
                    width: Some(inner_w - 28.0),
                    height: Some(24.0),
                    corner_radius: 5.0,
                    border_width: 1.0,
                    fill_color: BG_COMPOSER,
                    border_color: BORDER_SUBTLE,
                    text_color: [0.76, 0.82, 0.92, 1.0],
                    ..Default::default()
                },
            );
            tree.add_child(body, chip);
        }
    } else {
        for turn in session.turns.iter().rev().take(6).rev() {
            let is_user = matches!(turn.role, TurnRole::User | TurnRole::Steer);
            let badge = match turn.role {
                TurnRole::User => "You",
                TurnRole::Steer => "Steer (Queued)",
                TurnRole::Assistant => "Agent",
                TurnRole::System => "System",
            };
            let card_h = 44.0 + (turn.tool_calls.len().min(3) as f32) * 22.0;
            let card = tree.spawn(
                format!("TurnCard_{}", turn.id),
                WidgetKind::Panel,
                UiStyle {
                    direction: FlexDir::Column,
                    width: Some(inner_w - 16.0),
                    height: Some(card_h),
                    padding: 6.0,
                    gap: 3.0,
                    corner_radius: 6.0,
                    border_width: 1.0,
                    fill_color: if is_user { [0.13, 0.17, 0.24, 1.0] } else { BG_COMPOSER },
                    border_color: BORDER_SUBTLE,
                    ..Default::default()
                },
            );
            let msg = tree.spawn(
                format!("TurnText_{}", turn.id),
                WidgetKind::Label {
                    text: format!("[{badge}] {}", turn.content),
                    font_size: 12.0,
                },
                UiStyle {
                    width: Some(inner_w - 28.0),
                    height: Some(28.0),
                    text_color: TEXT_PRIMARY,
                    ..Default::default()
                },
            );
            tree.add_child(card, msg);

            for tc in turn.tool_calls.iter().take(3) {
                let st = match tc.status {
                    ToolCallStatus::Succeeded => "OK",
                    ToolCallStatus::Denied => "DENIED",
                    ToolCallStatus::Failed => "ERR",
                    _ => "...",
                };
                let pill = tree.spawn(
                    format!("ToolPill_{}", tc.call_id),
                    WidgetKind::Label {
                        text: format!("  [{st}] {} ({:.1}ms)", tc.tool_name, tc.duration_ms),
                        font_size: 11.0,
                    },
                    UiStyle {
                        width: Some(inner_w - 28.0),
                        height: Some(18.0),
                        corner_radius: 4.0,
                        fill_color: BG_CHIP,
                        text_color: if tc.status == ToolCallStatus::Succeeded {
                            [0.45, 0.88, 0.62, 1.0]
                        } else {
                            [0.95, 0.52, 0.45, 1.0]
                        },
                        ..Default::default()
                    },
                );
                tree.add_child(card, pill);
            }
            tree.add_child(body, card);
        }
    }
    tree.add_child(panel, body);

    // 3. Bottom Composer Card (Exact VS Code Figure 1 structure)
    let composer = tree.spawn(
        "AgentComposerCard",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(inner_w),
            height: Some(composer_h),
            padding: 8.0,
            gap: 6.0,
            corner_radius: 8.0,
            border_width: 1.0,
            fill_color: BG_COMPOSER,
            border_color: [0.27, 0.30, 0.36, 1.0],
            ..Default::default()
        },
    );
    let cw = (inner_w - 16.0).max(120.0);

    // 3a. Mid-task Steering Tip / Active Queue Banner
    let tip_text = if state.agent.steer_queue.is_empty() {
        "Tip: Steer mid-task with follow-up messages (queued in order).".to_string()
    } else {
        format!(
            "Queued follow-ups ({}): {}",
            state.agent.steer_queue.len(),
            state
                .agent
                .steer_queue
                .items()
                .front()
                .map(|p| p.message.as_str())
                .unwrap_or("")
        )
    };
    let tip = tree.spawn(
        "AgentSteerTip",
        WidgetKind::Label {
            text: tip_text,
            font_size: 11.0,
        },
        UiStyle {
            width: Some(cw),
            height: Some(26.0),
            padding: 4.0,
            corner_radius: 5.0,
            fill_color: BG_TIP,
            text_color: TEXT_MUTED,
            ..Default::default()
        },
    );
    tree.add_child(composer, tip);

    // 3b. Context Attachment Chips Row (`+` + `[RS] main.rs` + ...)
    let chips_row = tree.spawn(
        "AgentContextRow",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Row,
            width: Some(cw),
            height: Some(24.0),
            gap: 5.0,
            ..Default::default()
        },
    );
    let add_ctx = tree.spawn(
        "AgentAttachBtn",
        WidgetKind::Button {
            label: "+".into(),
            hovered: false,
            pressed: false,
        },
        UiStyle {
            width: Some(22.0),
            height: Some(22.0),
            corner_radius: 4.0,
            border_width: 1.0,
            fill_color: BG_CHIP,
            border_color: BORDER_SUBTLE,
            text_color: TEXT_PRIMARY,
            ..Default::default()
        },
    );
    tree.add_child(chips_row, add_ctx);
    for (idx, att) in session.attachments.iter().take(3).enumerate() {
        let label = format!("{} {}", att.icon_badge(), att.chip_label());
        let chip_w = (label.len() as f32 * 7.2 + 16.0).clamp(64.0, 128.0);
        let chip = tree.spawn(
            format!("AgentChip_{idx}"),
            WidgetKind::Button {
                label,
                hovered: false,
                pressed: false,
            },
            UiStyle {
                width: Some(chip_w),
                height: Some(22.0),
                corner_radius: 4.0,
                border_width: 1.0,
                fill_color: BG_CHIP,
                border_color: BORDER_SUBTLE,
                text_color: [0.80, 0.85, 0.94, 1.0],
                ..Default::default()
            },
        );
        tree.add_child(chips_row, chip);
    }
    tree.add_child(composer, chips_row);

    // 3c. Prompt Input Box (`Chat with Copilot`) — live typing + IME + focus ring
    let prompt_focused = state.focused_input == crate::state::FocusedInput::AgentPrompt;
    let display_draft = if prompt_focused && !state.ime_preedit.is_empty() {
        format!("{}{}", state.agent_draft, state.ime_preedit)
    } else if prompt_focused && !state.agent_draft.is_empty() {
        format!("{}|", state.agent_draft)
    } else {
        state.agent_draft.clone()
    };
    let input = tree.spawn(
        "AgentPromptInput",
        WidgetKind::TextInput {
            value: display_draft,
            placeholder: "Chat with Copilot (click to type, Enter to send)".into(),
            focused: prompt_focused,
            ime_preedit: state.ime_preedit.clone(),
        },
        UiStyle {
            width: Some(cw),
            height: Some(38.0),
            padding: 4.0,
            corner_radius: 5.0,
            border_width: 1.0,
            fill_color: [0.085, 0.092, 0.108, 1.0],
            border_color: if prompt_focused { ACCENT_BLUE } else { BORDER_SUBTLE },
            text_color: TEXT_PRIMARY,
            ..Default::default()
        },
    );
    tree.add_child(composer, input);

    // 3d. Bottom Toolbar (`+` | `</> Agent` | `Model` | `^` Send)
    let footer = tree.spawn(
        "AgentFooterRow",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Row,
            width: Some(cw),
            height: Some(26.0),
            gap: 6.0,
            ..Default::default()
        },
    );
    let mode_btn = tree.spawn(
        "AgentModeBtn",
        WidgetKind::Button { label: format!("</> {}", session.mode.label()), hovered: false, pressed: false },
        pill_style(82.0, 24.0, BG_CHIP, TEXT_PRIMARY),
    );
    let model_short = match session.model_id.as_str() {
        "mengine/local-agent" => "Local Agent",
        "claude-sonnet-4" => "Claude 4",
        "gpt-4.1" => "GPT-4.1",
        "gemini-2.5-pro" => "Gemini 2.5",
        "deepseek-chat" => "DeepSeek V3",
        "ollama/qwen2.5-coder:14b" => "Qwen 14B",
        other => other,
    };
    let model_btn = tree.spawn(
        "AgentModelBtn",
        WidgetKind::Button { label: model_short.into(), hovered: false, pressed: false },
        pill_style(112.0, 24.0, BG_CHIP, TEXT_MUTED),
    );
    let foot_pad = tree.spawn(
        "AgentFooterSpacer",
        WidgetKind::Panel,
        UiStyle { width: Some((cw - 82.0 - 112.0 - 46.0 - 18.0).max(4.0)), height: Some(24.0), ..Default::default() },
    );
    let send_label = if state.agent.run_state == AgentRunState::Running { "Stop" } else { "Send" };
    let send_btn = tree.spawn(
        "AgentSendBtn",
        WidgetKind::Button { label: send_label.into(), hovered: false, pressed: false },
        pill_style(46.0, 24.0, ACCENT_BLUE, [1.0, 1.0, 1.0, 1.0]),
    );
    tree.add_child(footer, mode_btn);
    tree.add_child(footer, model_btn);
    tree.add_child(footer, foot_pad);
    tree.add_child(footer, send_btn);
    tree.add_child(composer, footer);

    tree.add_child(panel, composer);
    panel
}
