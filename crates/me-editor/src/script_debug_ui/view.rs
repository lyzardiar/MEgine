use super::{PausedSite, SessionPhase};
use crate::{kit, state::EditorState, theme_ext::{hex, pk}};
use me_ui::{Align, FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind, icons::lucide as ic};

pub(super) const PAUSED_BG: [f32; 4] = hex(0x2A2012);
pub(super) const ERROR_BG: [f32; 4] = hex(0x2E1A1E);
const LISTENING_BG: [f32; 4] = hex(0x1C2634);
const ATTACHED_BG: [f32; 4] = hex(0x1B2E24);
const PAUSED_PILL: [f32; 4] = hex(0x3A2B14);

fn filename(site: &PausedSite) -> &str { site.location.script_path.rsplit(['/', '\\']).next().unwrap_or("Script") }

struct Pill {
    label: String,
    glyph: char,
    fill: [f32; 4],
    color: [f32; 4],
    border: f32,
}

fn pill(state: &EditorState, width: f32) -> Pill {
    let port = state.code.debugger.port().unwrap_or(state.code.debugger.requested_port);
    let client = state.code.debugger.client();
    let compact = width < 1100.0;
    let tiny = width < 900.0;
    let attached = |label| if tiny { format!(":{port}") } else if compact { format!("DAP :{port} ({})", client.breakpoints) }
        else { format!("{label} (:{port} · {} BPs)", client.breakpoints) };
    let (label, glyph, fill, color, border) = match state.code.debugger.phase(state.is_playing) {
        SessionPhase::Disabled => ("Debug: Off".into(), ic::TERMINAL, pk::CLEAR, pk::MUTED, 0.0),
        SessionPhase::ListeningIdle => (if tiny { format!(":{port}") } else if compact { format!("DAP :{port}") } else { format!("Debug :{port} (Waiting)") }, ic::CIRCLE, LISTENING_BG, pk::INFO, 1.0),
        SessionPhase::AttachedEdit => (attached("VS Code"), ic::CIRCLE, ATTACHED_BG, pk::OK, 1.0),
        SessionPhase::RunningPlay if client.attached => (attached("Debugging"), ic::CIRCLE, ATTACHED_BG, pk::OK, 1.0),
        SessionPhase::RunningPlay => (if compact { format!(":{port}") } else { format!("Debug Armed (:{port})") }, ic::CIRCLE, LISTENING_BG, pk::INFO, 1.0),
        SessionPhase::PausedAtSite => {
            let line = state.code.debugger.paused.as_ref().unwrap().location.line;
            (if tiny { format!(":{line}") } else if compact { format!("BP :{line}") } else { format!("DAP :{port} · PAUSED (:{line})") }, ic::PAUSE, PAUSED_PILL, pk::WARN, 1.5)
        }
        SessionPhase::PortConflict => {
            let busy = state.code.debugger.bind_error.as_ref().is_some_and(|(kind, _)| *kind == std::io::ErrorKind::AddrInUse);
            (if tiny { format!(":{port}") } else if busy { format!("Port {port} Busy") } else { format!("Port {port} Error") }, ic::TRIANGLE_ALERT, ERROR_BG, pk::ERR, 1.0)
        }
    };
    Pill { label, glyph, fill, color, border }
}

pub(crate) fn status_hover(state: &EditorState, width: f32) -> Option<String> {
    (width < 900.0 && state.hovered == "StatusDebugPill").then(|| pill(state, 1600.0).label)
}

pub(crate) fn build_status_pill(tree: &mut UiTree, state: &EditorState, width: f32) -> UiNodeId {
    let p = pill(state, width);
    let w = (kit::measure(&p.label, 11.0, FontKind::SansSemibold) + 36.0).max(48.0);
    let id = button(tree, state, "StatusDebugPill", Some(p.glyph), &p.label, w, 18.0, p.color, p.fill, true);
    tree.set_style(id, UiStyle { border_width: p.border, border_color: p.color, corner_radius: 9.0, ..tree.get(id).unwrap().style });
    id
}

pub(crate) fn play_badge(tree: &mut UiTree, state: &EditorState, w: f32) -> Option<UiNodeId> {
    const CAPTURED: &str = "PLAYING · Game Input (Esc to release)";
    let narrow = w < 900.0;
    let input_hint = w >= 1100.0 && !state.is_paused && state.code.debugger.paused.is_none();
    let (label, tint) = if let Some(site) = &state.code.debugger.paused {
        (if narrow { "BP".into() } else { format!("BREAKPOINT · {}:{}", filename(site), site.location.line) }, pk::WARN)
    } else if state.is_playing {
        let label = if state.is_paused { "PAUSED" } else if narrow { "PLAY" } else if !input_hint { "PLAYING" }
            else if state.game_input.captured { CAPTURED }
            else if crate::dock_host::panel_visible(state, "game_view") { "PLAYING · Click Game for input" }
            else { "PLAYING · Open Game for input" };
        (label.into(), pk::PINK)
    } else { return None };
    let cap = if w < 1100.0 { 164.0 } else { 260.0 };
    let width = kit::measure(if input_hint { CAPTURED } else { &label }, 11.0, FontKind::SansSemibold).min(cap) + if tint == pk::WARN { 18.0 } else { 1.0 };
    let row = kit::row(tree, "StatusPlayBadge", 20.0, 3.0, [0.0; 2]);
    tree.set_style(row, UiStyle { width: Some(width), flex_shrink: 0.0, ..tree.get(row).unwrap().style });
    if tint == pk::WARN {
        let icon = kit::icon(tree, "StatusPlayBadge::ic", ic::PAUSE, 11.0, tint);
        tree.add_child(row, icon);
    }
    let text = kit::text_grow(tree, "StatusPlayBadge::lbl", &label, 11.0, tint, FontKind::SansSemibold);
    tree.add_child(row, text);
    Some(row)
}

pub(crate) fn paused_height(state: &EditorState, width: f32) -> f32 {
    if state.code.debugger.paused.is_none() { return 0.0; }
    (if width < 420.0 { 48.0 } else { 28.0 }) + if crate::script_ui::dap_reload_pending(state) { 20.0 } else { 0.0 }
}

pub(crate) fn build_paused_banner(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, width: f32) {
    let Some(site) = &state.code.debugger.paused else { return };
    let pending = crate::script_ui::dap_reload_pending(state);
    let stacked = width < 420.0;
    let height = (if stacked { 48.0 } else { 28.0 }) + if pending { 20.0 } else { 0.0 };
    let wide = width >= 620.0;
    let icons = width < 280.0;
    let bar = tree.spawn("GameDebugPausedBar", WidgetKind::Panel, UiStyle {
        direction: FlexDir::Column, width: Some(width), height: Some(height), gap: 0.0, fill_color: PAUSED_BG, flex_shrink: 0.0, clip_children: true, ..Default::default()
    });
    let header = kit::row(tree, "GameDebugPausedBar::header", if stacked { 22.0 } else { 27.0 }, 4.0, [6.0; 2]);
    tree.add_child(bar, header);
    let line = format!("{}:{}", filename(site), site.location.line);
    let location = if (wide || stacked) && !site.function.is_empty() { format!("{line} · {}()", site.function) } else { line };
    if wide {
        let reason = kit::text(tree, "GameDebugPausedBar::reason", site.reason, 11.0, pk::WARN, FontKind::SansSemibold, None);
        tree.add_child(header, reason);
    }
    let actions = [
        ("DbgResumeBtn", ic::PLAY, "Continue", "F5", pk::OK, hex(0x233829)),
        ("DbgStepOverBtn", ic::CORNER_DOWN_RIGHT, "Step Over", "F10", pk::WARN, pk::CLEAR),
        ("DbgStepIntoBtn", ic::CHEVRON_DOWN, "Step In", "F11", pk::WARN, pk::CLEAR),
        ("DbgStepOutBtn", ic::CHEVRON_UP, "Step Out", "Out", pk::WARN, pk::CLEAR),
        ("DbgStopPlayBtn", ic::SQUARE, "Stop", "Stop", pk::ERR, hex(0x3A1E24)),
    ];
    let actions = actions.map(|(id, glyph, full, short, tint, fill)| {
        let label = if icons { "" } else if wide { full } else { short };
        let w = if icons { ((width - 32.0) / 5.0).clamp(24.0, 38.0) } else { kit::measure(label, 11.0, FontKind::SansSemibold) + 24.0 };
        (id, glyph, label, tint, fill, w)
    });
    let total = actions.iter().map(|action| action.5).sum::<f32>() + 20.0;
    let reason_w = if wide { kit::measure(site.reason, 11.0, FontKind::SansSemibold) + 7.0 } else { 0.0 };
    let loc_w = if stacked { width - 12.0 } else { width - 12.0 - total - reason_w };
    let loc = button(tree, state, "DbgPausedLocBtn", Some(ic::PAUSE), &location, loc_w.max(24.0), 20.0, pk::WARN, PAUSED_PILL, true);
    tree.add_child(header, loc);
    let row = if stacked {
        let row = kit::row(tree, "GameDebugPausedBar::actions", 25.0, 4.0, [6.0; 2]);
        tree.add_child(bar, row);
        row
    } else { header };
    for (id, glyph, label, tint, fill, w) in actions {
        let node = button(tree, state, id, Some(glyph), label, w, 20.0, tint, fill, true);
        tree.add_child(row, node);
    }
    if pending {
        let row = kit::row(tree, "GameDebugPausedBar::reload", 20.0, 0.0, [6.0; 2]);
        let label = kit::text_grow(tree, "GameDebugPausedBar::reloadState", crate::script_ui::DAP_RELOAD_PENDING, 11.0, pk::WARN, FontKind::SansSemibold);
        tree.add_child(row, label);
        tree.add_child(bar, row);
    }
    let border = tree.spawn("GameDebugPausedBar::line", WidgetKind::Panel, UiStyle { width: Some(width), height: Some(1.0), flex_shrink: 0.0, fill_color: pk::WARN, ..Default::default() });
    tree.add_child(bar, border);
    tree.add_child(parent, bar);
}

pub(crate) fn inspector_lock(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, w: f32) -> f32 {
    let Some(site) = &state.code.debugger.paused else { return 0.0 };
    let card = crate::inspector_panel::script::column(tree, "InspectorScriptDebugLock", 2.0, 8.0);
    tree.set_style(card, UiStyle { fill_color: PAUSED_BG, border_color: pk::WARN, border_width: 1.0, flex_shrink: 0.0, ..tree.get(card).unwrap().style });
    let text = format!("Paused at script breakpoint ({}:{}) — Scene & Inspector edits locked until Continue or Stop", filename(site), site.location.line);
    crate::inspector_panel::script::wrapped(tree, card, "InspectorScriptDebugLock::text", &text, pk::WARN, w - 20.0);
    if crate::script_ui::dap_reload_pending(state) {
        crate::inspector_panel::script::wrapped(tree, card, "InspectorScriptDebugLock::reload", crate::script_ui::DAP_RELOAD_PENDING, pk::WARN, w - 20.0);
    }
    let lines = tree.get(card).unwrap().children.len();
    let height = lines as f32 * 17.0 + lines.saturating_sub(1) as f32 * 2.0 + 16.0;
    tree.add_child(parent, card);
    height
}

pub(crate) fn attach_popover(tree: &mut UiTree, root: UiNodeId, state: &EditorState, width: f32, height: f32) {
    let Some(anchor) = crate::workspace::find_rect(tree, "StatusDebugPill") else { return };
    let port = state.code.debugger.port();
    let client = state.code.debugger.client();
    let paused = state.code.debugger.paused.is_some();
    let error = state.code.debugger.bind_error.as_ref();
    let conflict = error.is_some_and(|(kind, _)| *kind == std::io::ErrorKind::AddrInUse);
    let inspection = paused && state.code.debugger.inspection.open;
    let available = (height - crate::workspace::STATUS_H - 8.0).max(0.0);
    let breakpoints = super::breakpoints::List::new(state, available);
    let native = state.code.debugger.native_breakpoints();
    let w = (width - 8.0).max(0.0).min(if inspection || breakpoints.is_some() { 380.0 } else { 272.0 });
    let inner = (w - 18.0).max(0.0);
    let entry_w = (inner * 0.5 - 2.0).clamp(0.0, 96.0);
    let h = breakpoints.as_ref().map_or_else(|| {
        (if inspection { 226.0 } else if paused { 270.0 } else { 244.0 }) + if error.is_some() { 18.0 } else { 0.0 } + if conflict { 26.0 } else { 0.0 }
    }, super::breakpoints::List::height).min(available);
    let menu = tree.spawn("OpenMenu::ScriptDebugPopover", WidgetKind::Panel, UiStyle {
        width: Some(w), height: Some(h), absolute_pos: Some([anchor.x.clamp(4.0, (width - w - 4.0).max(4.0)), height - crate::workspace::STATUS_H - h - 4.0]),
        direction: FlexDir::Column, gap: 3.0, pad: Some([9.0, 8.0, 9.0, 8.0]), fill_color: pk::TITLE_BOX, border_color: pk::INPUT_BORDER,
        border_width: 1.0, corner_radius: 6.0, overlay: true, clip_children: true, ..Default::default()
    });
    if let Some(list) = breakpoints {
        list.build(tree, menu, state, inner);
        tree.add_child(root, menu);
        return;
    }
    if inspection {
        super::inspection::build(tree, menu, state, inner);
        let settings = button(tree, state, "DbgShowService", Some(ic::TERMINAL), "Debugger Settings", inner, 22.0, pk::TEXT, pk::INPUT, true);
        tree.add_child(menu, settings);
        let detach = button(tree, state, "DbgDetachClientBtn", Some(ic::X), "Disconnect VS Code Client", inner, 22.0, pk::TEXT, pk::INPUT, client.attached);
        if client.attached { tree.add_child(menu, detach); }
        tree.add_child(root, menu);
        return;
    }
    let title = kit::text_grow(tree, "ScriptDebugPopover::title", if native { "Script Debugger" } else { "Script Debugger (Local Loopback DAP)" }, 12.0, pk::TEXT, FontKind::SansSemibold);
    let header = kit::row(tree, "ScriptDebugPopover::header", 22.0, 4.0, [0.0; 2]);
    tree.add_child(header, title);
    if native {
        let entry = super::breakpoints::entry(tree, state, entry_w);
        tree.add_child(header, entry);
    }
    tree.add_child(menu, header);
    let toggle = format!("{} Server · 127.0.0.1:{}", if port.is_some() { "Disable" } else { "Enable" }, port.unwrap_or(state.code.debugger.requested_port));
    let add = |tree: &mut UiTree, id, icon, label, enabled| {
        let node = button(tree, state, id, Some(icon), label, inner, 22.0, pk::TEXT, pk::INPUT, enabled);
        tree.add_child(menu, node);
    };
    if paused { add(tree, "DbgShowInspection", ic::FILE_CODE_2, "Inspect Locals and Watch", true); }
    add(tree, "DbgToggleServiceBtn", if port.is_some() { ic::CHECK } else { ic::TERMINAL }, &toggle, !paused);
    if let Some((_, error)) = error {
        let info = kit::text(tree, "ScriptDebugPopover::bindError", error, 10.5, pk::ERR, FontKind::Sans, Some(inner));
        tree.add_child(menu, info);
    }
    if conflict { add(tree, "DbgBindDynamicPortBtn", ic::REFRESH_CW, "Use Free OS Port (:0)", !paused); }
    let probe = client.hook_probe_ms.map_or("–".into(), |ms| format!("{ms:.2} ms"));
    let dap = client.dap_p95_ms.map_or("–".into(), |ms| format!("{ms:.2} ms"));
    for (id, label) in [
        ("client", if client.attached { format!("Client · VS Code · {} verified BPs", client.breakpoints) } else { "Client · Disconnected".into() }),
        ("session", "Session · Library/Temp/dap-session.json".into()),
        ("latency", format!("Hook {probe} · DAP 4-Step p95 {dap}")),
    ] {
        let node = kit::text(tree, format!("ScriptDebugPopover::{id}"), &label, 10.5, pk::MUTED, FontKind::Sans, Some(inner));
        tree.add_child(menu, node);
    }
    add(tree, "DbgWriteLaunchJsonBtn", ic::FILE_CODE_2, "Generate / Update .vscode/launch.json", !paused);
    let inline = kit::row(tree, "ScriptDebugPopover::inline", 22.0, 4.0, [0.0; 2]);
    let copy_w = (inner * 0.35).min(85.0);
    let open = button(tree, state, "DbgOpenProjectInVscBtn", Some(ic::ARROW_RIGHT), "Open Project in VS Code", (inner - copy_w - 4.0).max(0.0), 22.0, pk::TEXT, pk::INPUT, true);
    let copy = button(tree, state, "DbgCopyEndpointBtn", Some(ic::COPY), "Endpoint", copy_w, 22.0, pk::TEXT, pk::INPUT, port.is_some());
    tree.add_child(inline, open);
    tree.add_child(inline, copy);
    tree.add_child(menu, inline);
    add(tree, "DbgRebuildCacheBtn", ic::REFRESH_CW, "Rebuild Script & Map Cache", !paused);
    add(tree, "DbgDetachClientBtn", ic::X, "Disconnect VS Code Client", client.attached);
    tree.add_child(root, menu);
}

pub(super) fn button(tree: &mut UiTree, state: &EditorState, id: &str, icon: Option<char>, text: &str, w: f32, h: f32, tint: [f32; 4], fill: [f32; 4], enabled: bool) -> UiNodeId {
    let node = tree.spawn(id, WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, UiStyle {
        direction: FlexDir::Row, width: Some(w), height: Some(h), gap: 4.0, pad: Some([if text.is_empty() { (w - 16.0) * 0.5 } else { 6.0 }, 0.0, if text.is_empty() { 0.0 } else { 5.0 }, 0.0]),
        align_items: Some(Align::Center), flex_shrink: 0.0, clip_children: true, corner_radius: 4.0,
        fill_color: if enabled && state.hovered == id { pk::HOVER } else { fill }, ..Default::default()
    });
    let tint = if enabled { tint } else { pk::MUTED };
    if let Some(icon) = icon {
        let icon = kit::icon(tree, format!("{id}::ic"), icon, 12.0, tint);
        tree.add_child(node, icon);
    }
    if !text.is_empty() {
        let label = kit::text_grow(tree, format!("{id}::lbl"), text, 11.0, tint, FontKind::SansSemibold);
        tree.add_child(node, label);
    }
    node
}
