use super::frame_debugger_graph_actions::{self as graph_actions, FrameDebuggerGraphUiState, RgFocus, RgView};
use super::frame_debugger_actions::{Attachment, Channel, FrozenCapture, Menu, PREVIEW_VIEW_ID, Pass, PreviewOptions, RecaptureStep, Report, Stage, Status, Target, Timing};
use super::frame_debugger_pixel_history::PixelHistoryUi;
use crate::{kit, state::{EditorState, FocusedInput}, theme_ext::{hex, pk, with_alpha}};
use me_app::App;
use me_gpu::wgpu;
use std::{cell::Cell, collections::HashSet};
use me_ui::{Align, FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};

const CARD: [f32; 4] = pk::POPOVER;
const BLUE: [f32; 4] = hex(0x1C314A);
const AMBER: [f32; 4] = hex(0x332718);
const GREEN: [f32; 4] = hex(0x173326);
#[path = "frame_debugger_tree.rs"]
mod event_list;
use event_list::{event_tree, pass_label};
#[path = "frame_debugger_graph_panel.rs"]
mod graph_panel;
#[path = "frame_debugger_stencil.rs"]
mod stencil;
#[path = "frame_debugger_pixel_panel.rs"]
mod pixel_panel;

pub(crate) struct FrameDebuggerUiState {
    pub(crate) target: Target, pub(crate) status: Status, pub(crate) session: Option<Box<dyn FrozenCapture>>,
    pub(crate) selected: usize, pub(crate) preferred: Attachment, pub(crate) options: PreviewOptions,
    pub(crate) zoom_pixel: bool, pub(crate) pan: [f32; 2], pub(crate) stage: Stage, pub(crate) search: String,
    pub(crate) search_cursor: usize, pub(crate) collapsed: HashSet<usize>, pub(crate) collapsed_submits: HashSet<usize>,
    pub(crate) graph: FrameDebuggerGraphUiState,
    pub(crate) pixel_history: PixelHistoryUi,
    pub(crate) details: bool, pub(crate) menu: Option<Menu>, pub(crate) target_size: [[u32; 2]; 2],
    pub(crate) left_width: Option<f32>, pub(crate) right_width: Option<f32>,
    pub(crate) tree_scroll: Cell<f32>, pub(crate) tree_max: Cell<f32>, pub(crate) reveal: Cell<bool>,
    pub(crate) details_scroll: Cell<f32>, pub(crate) details_max: Cell<f32>,
    pub(crate) notice: Option<String>, pub(crate) error: Option<String>, pub(crate) auto_paused: bool,
    pub(super) missed_frames: u8, pub(super) pre_debug_paused: Option<bool>, pub(super) user_overrode_pause: bool, pub(super) recapture: Option<RecaptureStep>,
    pub(crate) preview_dirty: bool, pub(crate) preview: Option<wgpu::TextureView>,
}

impl Default for FrameDebuggerUiState {
    fn default() -> Self {
        Self {
            target: Target::Game, status: Status::Disabled, session: None, selected: 0, preferred: Attachment::Color,
            options: PreviewOptions { depth_range: [0.0, 1.0], ..Default::default() },
            zoom_pixel: false, pan: [0.0; 2], stage: Stage::All, search: String::new(), search_cursor: 0,
            graph: FrameDebuggerGraphUiState::default(),
            pixel_history: PixelHistoryUi::default(),
            collapsed: HashSet::new(), collapsed_submits: HashSet::new(), details: false, menu: None, target_size: [[0; 2]; 2],
            left_width: None, right_width: None, tree_scroll: Cell::new(0.0), tree_max: Cell::new(0.0), reveal: Cell::new(false),
            details_scroll: Cell::new(0.0), details_max: Cell::new(0.0), notice: None, error: None, auto_paused: false,
            missed_frames: 0, pre_debug_paused: None, user_overrode_pause: false, recapture: None, preview_dirty: false, preview: None,
        }
    }
}

fn node(tree: &mut UiTree, parent: UiNodeId, id: impl Into<String>, style: UiStyle) -> UiNodeId {
    let node = tree.spawn(id, WidgetKind::Panel, style);
    tree.add_child(parent, node);
    node
}

fn bar(tree: &mut UiTree, parent: UiNodeId, id: &str, h: f32, fill: [f32; 4]) -> UiNodeId {
    node(tree, parent, id, UiStyle { height: Some(h), flex_shrink: 0.0, direction: FlexDir::Row, align_items: Some(Align::Center),
        pad: Some([5.0, 0.0, 5.0, 0.0]), gap: 4.0, fill_color: fill, corner_radius: 0.0, ..Default::default() })
}

fn caption(tree: &mut UiTree, parent: UiNodeId, id: impl Into<String>, text: &str, color: [f32; 4], width: Option<f32>, font: FontKind) {
    let label = if let Some(width) = width { kit::text(tree, id, text, 11.0, color, font, Some(width)) }
        else { kit::text_grow(tree, id, text, 11.0, color, font) };
    tree.add_child(parent, label);
}

#[derive(Clone, Copy)]
enum Button { Normal, Pink, Blue, Disabled }

fn button(tree: &mut UiTree, parent: UiNodeId, id: &str, text: &str, width: f32, mode: Button, state: &EditorState) -> UiNodeId {
    let (fill, border, fg) = match mode {
        Button::Normal => (if state.hovered == id { pk::HOVER } else { pk::INPUT }, pk::INPUT_BORDER, pk::TEXT),
        Button::Pink => (pk::SEL, pk::PINK, pk::HI),
        Button::Blue => (BLUE, pk::INFO, pk::HI),
        Button::Disabled => (pk::EDITOR, pk::LINE, pk::DIM),
    };
    let b = tree.spawn(id, WidgetKind::Button { label: String::new(), hovered: state.hovered == id, pressed: false }, UiStyle {
        height: Some(22.0), width: Some(width), flex_shrink: 0.0, gap: 0.0, direction: FlexDir::Row,
        fill_color: fill, border_color: border, border_width: 1.0, corner_radius: 4.0, align_items: Some(Align::Center), justify: Some(Align::Center), ..Default::default() });
    tree.add_child(parent, b);
    let label = tree.spawn(format!("{id}::Label"), WidgetKind::Label { text: text.into(), font_size: 11.0 },
        UiStyle { width: Some((width - 4.0).max(1.0)), height: Some(20.0), text_color: fg, text_align: me_ui::TextAlign::Center, ellipsis: true, ..Default::default() });
    tree.add_child(b, label);
    b
}

fn active(active: bool) -> Button { if active { Button::Blue } else { Button::Normal } }
fn enabled(enabled: bool) -> Button { if enabled { Button::Normal } else { Button::Disabled } }

fn slider(tree: &mut UiTree, parent: UiNodeId, id: &str, width: f32, t: f32, enabled: bool) {
    let root = node(tree, parent, id, UiStyle { width: Some(width), height: Some(22.0), flex_grow: if width == 0.0 { 1.0 } else { 0.0 },
        align_items: Some(Align::Stretch), justify: Some(Align::Center), gap: 0.0, ..Default::default() });
    let track = node(tree, root, format!("{id}::Track"), UiStyle { height: Some(6.0), fill_color: pk::TITLE, corner_radius: 0.0, direction: FlexDir::Row, gap: 0.0, ..Default::default() });
    if enabled {
        node(tree, track, format!("{id}::Progress"), UiStyle { flex_grow: t.clamp(0.0, 1.0), fill_color: pk::PINK, corner_radius: 0.0, ..Default::default() });
        node(tree, track, format!("{id}::Thumb"), UiStyle { width: Some(5.0), fill_color: pk::HI, corner_radius: 0.0, ..Default::default() });
        node(tree, track, format!("{id}::Remaining"), UiStyle { flex_grow: 1.0 - t.clamp(0.0, 1.0), corner_radius: 0.0, ..Default::default() });
    }
}

fn dropdown(tree: &mut UiTree, anchor: UiNodeId, id: &str, options: &[(&str, &str)], state: &EditorState, [x, y, width]: [f32; 3], row: bool) {
    let popup = node(tree, anchor, format!("{id}::Menu"), UiStyle { absolute_pos: Some([x, y]), popup: true,
        width: Some(width), direction: if row { FlexDir::Row } else { FlexDir::Column }, gap: 2.0, padding: 3.0,
        fill_color: CARD, border_color: pk::INPUT_BORDER, border_width: 1.0, corner_radius: 4.0, ..Default::default() });
    let button_width = if row { (width - 8.0) * 0.5 } else { width - 8.0 };
    for &(id, label) in options { button(tree, popup, id, label, button_width, Button::Normal, state); }
}

pub(crate) fn attach_target_menu(tree: &mut UiTree, state: &EditorState) -> bool {
    let trigger = match state.tools.frame_dbg.menu {
        Some(Menu::Target) => "Drop_FdTargetViewport",
        Some(Menu::EmptyTarget) => "Drop_FdEmptyTarget",
        _ => return false,
    };
    let Some((anchor, button)) = tree.iter().find(|(_, n)| n.name == trigger) else { return false };
    let rect = button.computed_rect;
    // A short dock can clip the panel below its minimum layout height.
    let mut parent = button.parent;
    let (mut left, mut top, mut right, mut bottom) = (f32::NEG_INFINITY, f32::NEG_INFINITY, f32::INFINITY, f32::INFINITY);
    while let Some(node) = parent.and_then(|id| tree.get(id)) {
        parent = node.parent;
        if !node.style.clip_children { continue; }
        let r = node.computed_rect;
        left = left.max(r.x);
        top = top.max(r.y);
        right = right.min(r.x + r.width);
        bottom = bottom.min(r.y + r.height);
    }
    if right - left < 8.0 || bottom - top < 28.0 { return false; }
    let below = rect.y + rect.height + 1.0;
    let above = rect.y - 1.0;
    let space = (bottom - below).max(above - top);
    let row = space < 52.0;
    let height = if row { 28.0 } else { 52.0 };
    let mut width = (right - left).min(130.0);
    let (x, y) = if space >= height {
        (rect.x.min(right - width).max(left), if below + height <= bottom { below } else { above - height })
    } else {
        // Keep a second click on the trigger from choosing the option under it.
        let after = rect.x + rect.width + 1.0;
        let before = rect.x - 1.0;
        let room = (right - after).max(before - left);
        if room < 8.0 { return false; }
        width = width.min(room);
        (if right - after >= width { after } else { before - width }, rect.y.min(bottom - height).max(top))
    };
    let options = if row { [("FdTargetGame", "Game"), ("FdTargetScene", "Scene")] } else { [("FdTargetGame", "Game View"), ("FdTargetScene", "Scene View")] };
    dropdown(tree, anchor, "FdTarget", &options, state, [x - rect.x, y - rect.y, width], row);
    true
}

fn badge(tree: &mut UiTree, parent: UiNodeId, id: &str, text: &str, width: f32, bg: [f32; 4], fg: [f32; 4]) -> UiNodeId {
    let pill = node(tree, parent, id, UiStyle { width: Some(width), height: Some(22.0), flex_shrink: 0.0, fill_color: bg, corner_radius: 4.0,
        align_items: Some(Align::Center), justify: Some(Align::Center), ..Default::default() });
    let label = tree.spawn(format!("{id}::Label"), WidgetKind::Label { text: text.into(), font_size: 10.5 },
        UiStyle { width: Some((width - 6.0).max(1.0)), height: Some(20.0), font: FontKind::Mono, text_color: fg, text_align: me_ui::TextAlign::Center, ellipsis: true, ..Default::default() });
    tree.add_child(pill, label);
    pill
}

fn toolbar(tree: &mut UiTree, root: UiNodeId, state: &EditorState, w: f32) -> f32 {
    let fd = &state.tools.frame_dbg;
    let wide = w >= 860.0;
    let narrow = w < 560.0;
    let compact = w < 300.0;
    let bar_h = if narrow { 26.0 } else { 32.0 };
    let controls = bar(tree, root, "FdToolbar", bar_h, pk::TITLE_BOX);
    let on = fd.status != Status::Disabled;
    button(tree, controls, "Btn_FdToggleEnable", if on { if wide { "● Enabled" } else { "● On" } } else { "○ Enable" },
        if wide { 80.0 } else if compact { 48.0 } else { 58.0 }, if on { Button::Pink } else { Button::Normal }, state);
    button(tree, controls, "Btn_FdRecapture", if wide { "↻ Recapture" } else { "↻" }, if wide { 85.0 } else if compact { 23.0 } else { 26.0 },
        enabled(matches!(fd.status, Status::Frozen | Status::Unavailable)), state);
    let [tw, th] = fd.live_size();
    let label = if wide { if tw > 0 { format!("{} View ({tw}×{th}) ▾", fd.target.name()) } else { format!("{} View ▾", fd.target.name()) } }
        else { format!("{} ▾", fd.target.name()) };
    button(tree, controls, "Drop_FdTargetViewport", &label, if wide { 151.0 } else if compact { 50.0 } else { 57.0 }, Button::Normal, state);
    if !narrow { transport(tree, controls, state, wide); }
    else { let gap = kit::spacer(tree, "FdToolbar::Gap"); tree.add_child(controls, gap); }
    if fd.status == Status::Armed {
        badge(tree, controls, "Badge_FdCapturing", &format!("◌ Capturing {}…", fd.target.name()), if narrow { 126.0 } else { 140.0 }, BLUE, pk::INFO);
    }
    if let Some(report) = fd.report() {
        let (gpu, bg, fg) = match report.timing {
            Timing::Hardware { total_ms: Some(ms), .. } => (if wide { format!("GPU: {ms:.2} ms (HW) · {} Passes", report.passes.len()) } else { format!("GPU {ms:.2}ms") }, GREEN, pk::OK),
            Timing::Hardware { total_ms: None, .. } => ("GPU: N/A".into(), AMBER, pk::WARN),
            Timing::Unsupported => ((if wide { "GPU Timing: N/A (Unsupported)" } else { "GPU: N/A" }).into(), AMBER, pk::WARN),
            Timing::Disabled => ((if wide { "GPU Timing: Off (Flag)" } else { "GPU: Off" }).into(), AMBER, pk::WARN),
        };
        badge(tree, controls, "Badge_FdGpuTiming", &gpu, if wide { 194.0 } else if compact { 58.0 } else if narrow { 72.0 } else { 81.0 }, bg, fg);
        badge(tree, controls, "Badge_FdCpuEncode", &if w >= 1030.0 { format!("CPU: {:.1} µs · {}", report.cpu_us, report.backend) } else { format!("CPU {:.0}µs", report.cpu_us) },
            if w >= 1030.0 { 130.0 } else if compact { 48.0 } else { 62.0 }, CARD, pk::MUTED);
    }
    if narrow {
        let steps = bar(tree, root, "FdToolbar::Transport", 26.0, pk::ZEBRA);
        transport(tree, steps, state, false);
    }
    if narrow { 52.0 } else { bar_h }
}

fn transport(tree: &mut UiTree, row: UiNodeId, state: &EditorState, wide: bool) {
    let fd = &state.tools.frame_dbg;
    let frozen = fd.status == Status::Frozen;
    for (id, label) in [("Btn_FdStepFirst", "|◄"), ("Btn_FdStepPrev", "◄")] {
        button(tree, row, id, label, 24.0, enabled(frozen && fd.selected > 0), state);
    }
    slider(tree, row, "Slider_FdStep", 0.0, fd.selected as f32 / fd.last().max(1) as f32, frozen);
    for (id, label) in [("Btn_FdStepNext", "►"), ("Btn_FdStepLast", "►|")] {
        button(tree, row, id, label, 24.0, enabled(frozen && fd.selected < fd.last()), state);
    }
    let jumped = !wide && fd.graph.jumped_event == Some(fd.selected);
    let label = if !frozen { "— / —".into() } else if jumped { format!("Event #{}", fd.selected) }
        else if wide { format!("Event {} / {}", fd.selected, fd.last()) } else { format!("#{}/{}", fd.selected, fd.last()) };
    badge(tree, row, "Lbl_FdStepCounter", &label, if wide { 92.0 } else if jumped { 76.0 } else { 58.0 }, CARD, pk::INFO);
}

fn status_body(tree: &mut UiTree, root: UiNodeId, state: &EditorState, w: f32, h: f32) {
    let fd = &state.tools.frame_dbg;
    let warning = fd.status == Status::Unavailable;
    if fd.status == Status::Disabled && h < 26.0 { return; }
    let show_title = fd.status != Status::Disabled || h >= 68.0;
    let pad_y = if show_title { 8.0 } else { ((h - 26.0) * 0.5).min(8.0) };
    let body = node(tree, root, "FdStatusBody", UiStyle { height: Some(h), align_items: Some(Align::Center), justify: Some(Align::Center), ..Default::default() });
    let card = node(tree, body, "FdStatusCard", UiStyle { width: Some((w - 12.0).min(500.0).max(1.0)), pad: Some([8.0, pad_y, 8.0, pad_y]), gap: 4.0, corner_radius: 4.0,
        fill_color: if warning { AMBER } else if fd.status == Status::Armed { BLUE } else { CARD }, ..Default::default() });
    if show_title {
        let title = match fd.status {
            Status::Armed => format!("◌ Capturing {} View…", fd.target.name()),
            Status::Unavailable => if fd.error.is_some() { "⚠ Capture unavailable".into() } else { format!("⚠ {} View is closed or has zero size (0×0)", fd.target.name()) },
            _ => "Frame Debugger is Disabled".into(),
        };
        let line = bar(tree, card, "FdStatusCard::Title", 22.0, pk::CLEAR);
        caption(tree, line, "FdStatusCard::Title::Label", fd.error.as_deref().unwrap_or(&title), if warning { pk::WARN } else { pk::HI }, None, FontKind::SansSemibold);
    }
    let row = bar(tree, card, "FdStatusCard::Actions", 26.0, pk::CLEAR);
    match fd.status {
        Status::Disabled => {
            let label = format!("Target: {} ▾", fd.target.name());
            button(tree, row, "Drop_FdEmptyTarget", &label, 99.0, Button::Normal, state);
            button(tree, row, "Btn_FdEmptyCapture", "● Enable & Capture", (w - 141.0).clamp(1.0, 125.0), Button::Pink, state);
        }
        Status::Unavailable => {
            button(tree, row, "Btn_FdOpenTargetViewport", &format!("Open {} View & Capture", fd.target.name()), 153.0, Button::Blue, state);
            button(tree, row, "Btn_FdCancel", "Cancel", 53.0, Button::Normal, state);
            if fd.target == Target::Game && fd.target_size[1].iter().all(|&n| n > 0) {
                let row = if w < 424.0 { bar(tree, card, "FdStatusCard::Switch", 24.0, pk::CLEAR) } else { row };
                button(tree, row, "Btn_FdSwitchTarget", "Switch to Scene View", 123.0, Button::Normal, state);
            }
        }
        _ => caption(tree, row, "FdStatusCard::Capture::Hint", if fd.auto_paused { "Auto-Paused Play" } else { "Waiting for the target viewport" }, pk::INFO, None, FontKind::Sans),
    }
    if fd.status == Status::Disabled && h >= 92.0 {
        let line = bar(tree, card, "FdStatusCard::Hint", 20.0, pk::CLEAR);
        caption(tree, line, "FdStatusCard::Hint::Label", "Ctrl+8 Open panel · F5 Capture", pk::MUTED, None, FontKind::Sans);
    }
}

fn preview(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, report: &Report, w: f32, h: f32, mode: Option<bool>) {
    let fd = &state.tools.frame_dbg;
    let pane = node(tree, parent, "FdPreviewPane", UiStyle { width: Some(w), height: Some(h), clip_children: true, gap: 0.0, ..Default::default() });
    if let Some(split) = mode { graph_panel::center_bar(tree, pane, state, w, split); }
    let tabs = bar(tree, pane, "FdPreviewPane::PixelTabs", 25.0, pk::TITLE_BOX);
    button(tree, tabs, "Tab_FdImage", "Image", 58.0, active(!fd.pixel_history.page), state);
    button(tree, tabs, "Tab_FdPixelHistory", "Pixel History", 94.0, active(fd.pixel_history.page), state);
    let h = (h - 25.0 - if mode.is_some() { 26.0 } else { 0.0 }).max(0.0);
    if fd.pixel_history.page { pixel_panel::build(tree, pane, state, w, h); return; }
    let directional = fd.attachment(Attachment::Basis0).is_some();
    if directional {
        let attachments = bar(tree, pane, "FdPreviewPane::LightmapAttachments", 28.0, pk::ZEBRA);
        for (kind, id, label) in Attachment::LIGHTMAP {
            button(tree, attachments, id, label, 44.0, active(fd.options.attachment == kind), state);
        }
        stencil::tab(tree, attachments, state);
    }
    let row = bar(tree, pane, "FdPreviewPane::Controls", 28.0, pk::ZEBRA);
    if !directional {
        for (id, label, kind) in [("Tab_FdAttachColor0", "Color0", Attachment::Color), ("Tab_FdAttachDepth", "Depth", Attachment::Depth)] {
            let mode = if fd.attachment(kind).is_none() { Button::Disabled } else { active(fd.options.attachment == kind) };
            button(tree, row, id, label, 49.0, mode, state);
        }
        stencil::tab(tree, row, state);
    }
    let depth = fd.options.attachment == Attachment::Depth;
    let stencil = fd.options.attachment == Attachment::Stencil;
    let split_zoom = !directional && w < if stencil { 312.0 } else { 352.0 };
    let zoom = if split_zoom { bar(tree, pane, "FdPreviewPane::Zoom", 28.0, pk::ZEBRA) } else { row };
    let split_width = if depth { 682.0 } else { 636.0 };
    let split = stencil || w < split_width - if directional { 159.0 } else { 0.0 };
    let params = if split { bar(tree, pane, "FdPreviewPane::Parameters", 28.0, pk::ZEBRA) } else { row };
    if stencil { stencil::legend(tree, params); }
    else if depth {
        button(tree, params, "Btn_FdDepthAuto", "Auto Contrast", 84.0, active(!fd.options.depth_linear), state);
        button(tree, params, "Btn_FdDepthLinear", "Linear Near..Far", 92.0, active(fd.options.depth_linear), state);
        if !fd.options.depth_linear {
            let width = if w < 290.0 { 22.0 } else { 36.0 };
            slider(tree, params, "Slider_FdDepthMin", width, fd.options.depth_range[0], true);
            slider(tree, params, "Slider_FdDepthMax", width, fd.options.depth_range[1], true);
            if w >= 350.0 { caption(tree, params, "FdDepthRange", &format!("{:.2}…{:.2}", fd.options.depth_range[0], fd.options.depth_range[1]), pk::INFO, Some(62.0), FontKind::Mono); }
        }
    } else {
        if w < 380.0 {
            let label = Channel::ALL.iter().find(|(channel, _)| *channel == fd.options.channel).unwrap().1;
            let anchor = button(tree, params, "Drop_FdChannel", &format!("Chan: {label} ▾"), 84.0, Button::Normal, state);
            if fd.menu == Some(Menu::Channel) {
                dropdown(tree, anchor, "FdChannel", &[("Btn_FdChanRGBA", "RGBA"), ("Btn_FdChanRGB", "RGB"),
                    ("Btn_FdChanR", "R"), ("Btn_FdChanG", "G"), ("Btn_FdChanB", "B"), ("Btn_FdChanA", "A")], state, [0.0, 23.0, 130.0], false);
            }
        } else {
            for (channel, label) in Channel::ALL {
                button(tree, params, &format!("Btn_FdChan{label}"), label, if label.len() > 1 { 34.0 } else { 22.0 },
                    if fd.options.channel == channel { Button::Pink } else { Button::Normal }, state);
            }
        }
        slider(tree, params, "Slider_FdExposure", if split { 48.0 } else { 42.0 }, (fd.options.exposure + 6.0) / 12.0, true);
        button(tree, params, "Btn_FdExposureReset", &format!("{:+.1} EV", fd.options.exposure), 55.0, Button::Normal, state);
    }
    button(tree, zoom, "Btn_FdZoomFit", "Fit", 29.0, active(!fd.zoom_pixel), state);
    button(tree, zoom, "Btn_FdZoom1To1", "1:1", 29.0, active(fd.zoom_pixel), state);
    pixel_panel::pick_button(tree, zoom, state);
    if !stencil { button(tree, zoom, "Btn_FdToggleCheckerBg", "Bg ▦", 36.0,
        if depth || fd.options.channel != Channel::Rgba { Button::Disabled } else { active(fd.options.checker) }, state); }
    let feedback = if fd.pixel_history.picking {
        Some(fd.pixel_geometry().map_or_else(|| "Updating preview…".into(), |geometry| {
            fd.picked_preview_pixel(geometry).map_or_else(|| "Outside image".into(), |[x, y]| format!("Pixel ({x}, {y})"))
        }))
    } else { fd.pixel_readiness().err().map(str::to_owned) };
    let has_readiness = !fd.pixel_history.picking && feedback.is_some();
    if has_readiness && let Some(feedback) = &feedback {
        let row = bar(tree, pane, "FdPreviewPane::PixelFeedback", 20.0, pk::ZEBRA);
        caption(tree, row, "FdPixelReadiness", feedback, pk::WARN, None, FontKind::Sans);
    }
    let [fw, fh] = report.target_size;
    let [lw, lh] = fd.live_size();
    let resized = lw > 0 && lh > 0 && [lw, lh] != [fw, fh] && (fd.graph.view != RgView::Split || mode.is_some());
    if resized {
        let resize = bar(tree, pane, "FdPreviewPane::Resize", 24.0, BLUE);
        caption(tree, resize, "FdPreviewPane::Resize::Label", &format!("Frozen at {fw}×{fh}"), pk::INFO, None, FontKind::Mono);
        button(tree, resize, "Btn_FdResizeCapture", &format!("↻ Recapture {lw}×{lh}"), 145.0, Button::Normal, state);
    }
    let viewport = tree.spawn("FdAttachmentViewport", WidgetKind::ViewportSlot { view_id: PREVIEW_VIEW_ID, title: "Attachment Preview".into() },
        UiStyle { width: Some(w), height: Some((h - 52.0 - 28.0 * [directional, split, split_zoom].into_iter().filter(|row| *row).count() as f32 - if resized { 24.0 } else { 0.0 } - if has_readiness { 20.0 } else { 0.0 }).max(0.0)),
            corner_radius: 0.0, fill_color: hex(0x0D1015), ..Default::default() });
    tree.add_child(pane, viewport);
    let footer = bar(tree, pane, "FdPreviewPane::Meta", 24.0, pk::ZEBRA);
    if fd.pixel_history.picking && let Some(feedback) = &feedback {
        caption(tree, footer, "FdPixelFeedback", feedback, pk::INFO, None, FontKind::Sans);
    } else if let Some(a) = fd.attachment(fd.options.attachment) {
        caption(tree, footer, "FdPreviewPane::Meta::Label", &format!("Target: {} · {}×{} · {} · {}", a.name, a.size[0], a.size[1], a.format, a.color_note), pk::MUTED, None, FontKind::Sans);
    }
}

fn details(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, app: &App, w: f32, h: f32) {
    let fd = &state.tools.frame_dbg;
    let Some((event, pass)) = fd.current() else { return };
    let pane = node(tree, parent, "FdStatePane", UiStyle { width: Some(w), height: Some(h), gap: 0.0, clip_children: true, ..Default::default() });
    let header = bar(tree, pane, "FdStatePane::Header", 28.0, pk::ZEBRA);
    if let Some(no_event) = fd.pixel_history.reveal_pass.filter(|_| fd.pixel_history.reveal_event.is_none()).and_then(|index| fd.report()?.passes.get(index)) {
        caption(tree, header, "FdStatePane::NoEvent", "No captured event", pk::INFO, None, FontKind::SansSemibold);
        let row = bar(tree, pane, "FdStatePane::LocatedPass", 28.0, CARD);
        caption(tree, row, "FdStatePane::LocatedPass::Name", &no_event.label, pk::TEXT, None, FontKind::Sans);
        return;
    }
    if fd.graph.focus == RgFocus::State { graph_panel::line(tree, header, "FdStatePane::Focus", [0.0, 0.0], [w, 1.0], pk::PINK); }
    caption(tree, header, "FdStatePane::Header::Label", &format!("Draw Call & Pipeline State (#{})", fd.selected), pk::HI, None, FontKind::SansSemibold);
    let view = node(tree, pane, "FdStateScroll", UiStyle { height: Some((h - 28.0).max(0.0)), clip_children: true, gap: 0.0, ..Default::default() });
    let report = fd.report().unwrap();
    let timing = pass.gpu_ms.map_or_else(|| match report.timing { Timing::Disabled => "N/A (disabled by flag)".into(), Timing::Unsupported => "N/A (TimestampQuery unsupported)".into(),
        _ if event.pass >= 128 => "N/A (Pool Full)".into(), _ => "N/A".into() }, |ms| format!("{ms:.2} ms (Pass-level HW query)"));
    let summary = vec![format!("Event #{} · {}", fd.selected, event.kind), format!("Submit #{} · {}", pass.submit, pass_label(pass, event.pass)),
        format!("Pass GPU Time: {timing}"), format!("Event CPU Encode: {:.1} µs", event.cpu_us), "WGPU timestamps measure RenderPass boundaries.".into()];
    let mut pipeline = vec![format!("Pipeline: {}", event.pipeline)];
    pipeline.extend(event.pipeline_state.iter().cloned());
    let attach = |kind| fd.attachment(kind).map(|a| format!("{}×{} {}", a.size[0], a.size[1], a.format));
    if let Some(size) = attach(fd.options.attachment) { pipeline.push(format!("Target: {size}")); }
    let mut graph = vec![format!("Reads: {}", list(&pass.reads)), format!("Writes: {}", list(&pass.writes)), format!("Bindings: {}", list(&event.bindings))];
    let linked = graph_actions::shared(fd).and_then(|r| r.graph_node_for_event(fd.selected as u32));
    if let Some((compiled, n)) = linked {
        let step = n.status;
        if let me_render::GraphNodeStatus::Live { exec_step } = step {
            graph.insert(0, format!("Graph Node: [S{exec_step} · N{}] {} ({}/{})", n.node_id, n.name,
                n.pass_indices.iter().position(|&p| p as usize == event.pass).map_or(0, |i| i + 1), n.pass_indices.len()));
        }
        for (label, ids) in [("Read", &n.reads), ("Write", &n.writes)] {
            graph.extend(ids.iter().filter_map(|&id| compiled.resources.get(id as usize)).map(|r| format!("{label}: {}", graph_panel::resource_label(r))));
        }
    }
    graph.push(format!("Attachments: {}", pass.attachments.iter().flatten().map(|info| info.name.as_str())
        .collect::<Vec<_>>().join(", ")));
    let ping = event.entity.is_some_and(|entity| app.world.get_entity(entity).is_ok());
    let cards = [("Card_FdEventSummary", "Event & Timing", summary.as_slice(), false), ("Card_FdSourceSummary", "Geometry / Batch Source", event.source.as_slice(), ping),
        ("Card_FdPipelineState", "Pipeline State", pipeline.as_slice(), false), ("Card_FdGraphBindings", "Bindings & RenderGraph", graph.as_slice(), false)];
    let cards = cards.map(|(id, title, lines, ping)| (id, title, wrap_details(lines, w - 32.0), ping));
    let quad_sources: Vec<_> = fd.world_quad_event().into_iter().flat_map(|event| event.quad_sources.iter().enumerate())
        .filter_map(|(i, span)| {
            let entity = me_ecs::Entity::try_from_bits(span.entity_bits).filter(|_| span.entity_bits != 0)?;
            let group = fd.session.as_ref().and_then(|session| session.owning_group(entity));
            let name = |entity: me_ecs::Entity| app.world.get::<me_scene::SceneName>(entity).map_or_else(|| format!("Entity {}", entity.to_bits()), |name| name.0.clone());
            let via = group.map_or_else(String::new, |group| format!(" (via {})", name(group)));
            let (start, end) = span.instances;
            Some((i, format!("Quad {start}..{end} · {} · {}{via}", span.kind, name(entity)), app.world.get_entity(entity).is_ok()))
        }).map(|(i, text, live)| (i, wrap_details(&[text], w - 32.0), live && event.entity.is_none())).collect();
    let quad_height = if quad_sources.is_empty() { 0.0 } else { 18.0 + quad_sources.iter().map(|(_, lines, live)|
        lines.len() as f32 * 17.0 + if *live { 22.0 } else { 0.0 }).sum::<f32>() };
    let max = (quad_height + cards.iter().map(|(id, _, lines, ping)| 32.0 + lines.len() as f32 * 17.0 + if *ping || *id == "Card_FdGraphBindings" && linked.is_some() { 22.0 } else { 0.0 }).sum::<f32>() + 8.0 - (h - 28.0)).max(0.0);
    fd.details_max.set(max);
    let content = node(tree, view, "FdStateCards", UiStyle { absolute_pos: Some([4.0, 4.0 - fd.details_scroll.get().min(max)]), width: Some((w - 8.0).max(1.0)),
        gap: 4.0, ..Default::default() });
    for (id, title, lines, ping) in cards {
        let card = node(tree, content, id, UiStyle { fill_color: CARD, corner_radius: 4.0, border_width: 1.0, border_color: pk::FLOAT_BORDER, padding: 4.0, gap: 0.0, ..Default::default() });
        let r = bar(tree, card, &format!("{id}::Title"), 18.0, pk::CLEAR);
        caption(tree, r, format!("{id}::Title::Label"), title, pk::HI, None, FontKind::SansSemibold);
        for (i, text) in lines.iter().enumerate() {
            let r = bar(tree, card, &format!("{id}::Row{i}"), 17.0, pk::CLEAR);
            caption(tree, r, format!("{id}::Row{i}::Label"), text, pk::TEXT, None, FontKind::Sans);
        }
        if ping { button(tree, card, "Btn_FdPingEntity", "Select Entity in Scene", 134.0, Button::Normal, state); }
        if id == "Card_FdSourceSummary" && !quad_sources.is_empty() {
            let heading = bar(tree, card, "Card_FdSourceSummary::QuadHeader", 18.0, pk::CLEAR);
            caption(tree, heading, "Card_FdSourceSummary::QuadHeader::Label", "Quad Sources", pk::HI, None, FontKind::SansSemibold);
            for (i, lines, live) in &quad_sources {
                for (j, line) in lines.iter().enumerate() {
                    let id = format!("Card_FdSourceSummary::Quad{i}_{j}");
                    let row = bar(tree, card, &id, 17.0, pk::CLEAR);
                    caption(tree, row, format!("{id}::Label"), line, pk::TEXT, None, FontKind::Sans);
                }
                if *live {
                    button(tree, card, &format!("Btn_FdPingQuad_{i}"), "Select Entity in Scene", 134.0, Button::Normal, state);
                }
            }
        }
        if id == "Card_FdGraphBindings" && linked.is_some() { button(tree, card, "Btn_FdOpenInGraph", "Inspect in RenderGraph", 144.0, Button::Normal, state); }
    }
}

fn wrap_details(lines: &[String], width: f32) -> Vec<String> {
    let mut out = Vec::new();
    for text in lines {
        let mut line = String::new();
        for word in text.split_whitespace() {
            let next = if line.is_empty() { word.to_owned() } else { format!("{line} {word}") };
            if !line.is_empty() && kit::measure(&next, 11.0, FontKind::Sans) > width {
                out.push(std::mem::take(&mut line));
                line.push_str(word);
            } else { line = next; }
        }
        out.push(line);
    }
    out
}

fn list(values: &[String]) -> String { if values.is_empty() { "—".into() } else { values.join(", ") } }

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, w: f32, h: f32) -> UiNodeId {
    let fd = &state.tools.frame_dbg;
    fd.graph.panel_width.set(w);
    let root = tree.spawn("FrameDebuggerBody", WidgetKind::Panel, UiStyle { width: Some(w), height: Some(h), fill_color: pk::EDITOR,
        flex_shrink: 0.0, corner_radius: 0.0, clip_children: true, gap: 0.0, ..Default::default() });
    let mut body_h = (h - toolbar(tree, root, state, w)).max(0.0);
    if let Some(reason) = &fd.notice {
        let notice = bar(tree, root, "Banner_FdInvalidated", 28.0, BLUE);
        caption(tree, notice, "Banner_FdInvalidated::Label", &format!("ℹ Capture closed ({reason}) — live viewport restored."), pk::INFO, None, FontKind::Sans);
        button(tree, notice, "Btn_FdCaptureAgain", "Capture Again", 90.0, Button::Normal, state);
        button(tree, notice, "Btn_FdDismissInvalidated", "×", 22.0, Button::Normal, state);
        body_h = (body_h - 28.0).max(0.0);
    } else if fd.auto_paused && fd.status == Status::Frozen {
        let paused = bar(tree, root, "Badge_FdAutoPaused", 20.0, BLUE);
        caption(tree, paused, "Badge_FdAutoPaused::Label", "Auto-Paused Play", pk::INFO, None, FontKind::Sans);
        body_h = (body_h - 20.0).max(0.0);
    }
    let Some(report) = fd.report() else { status_body(tree, root, state, w, body_h); return root };
    let wide = w >= 860.0;
    let narrow = w < 560.0;
    let body = node(tree, root, "FdBody", UiStyle { width: Some(w), height: Some(body_h), direction: if narrow { FlexDir::Column } else { FlexDir::Row },
        flex_shrink: 0.0, gap: 0.0, corner_radius: 0.0, clip_children: true, ..Default::default() });
    let left = if wide { fd.left_width.unwrap_or(w * 0.26).clamp(260.0, 380.0).min((w - 608.0).max(260.0)) } else if narrow { w } else { 220.0 };
    let upper = if narrow { (body_h * 0.42).max(110.0).min((body_h - 65.0).max(0.0)) } else { body_h };
    event_tree(tree, body, state, report, left, upper);
    if wide {
        splitter(tree, body, "FdSplitLeft", body_h);
        let right = fd.right_width.unwrap_or(w * 0.28).clamp(280.0, 400.0).min((w - left - 328.0).max(280.0));
        let width = w - left - right - 8.0;
        match fd.graph.view {
            RgView::Graph | RgView::Split if fd.graph.view == RgView::Graph || w >= 960.0 => {
                let center = node(tree, body, "FdCenterPane", graph_panel::section_style(width, body_h));
                graph_panel::center_bar(tree, center, state, width, w >= 960.0);
                let height = (body_h - 26.0).max(0.0);
                let preview_h = if fd.graph.view == RgView::Split { (height * 0.4).round() } else { 0.0 };
                if preview_h > 0.0 { preview(tree, center, state, report, width, preview_h, None); }
                graph_panel::build(tree, center, state, [width, height - preview_h], w);
            }
            _ => preview(tree, body, state, report, width, body_h, Some(w >= 960.0)),
        }
        splitter(tree, body, "FdSplitRight", body_h);
        details(tree, body, state, app, right, body_h);
    } else {
        let width = if narrow { w } else { w - left };
        let height = if narrow { body_h - upper } else { body_h };
        let tabbed = node(tree, body, "FdTabbed", UiStyle { width: Some(width), height: Some(height), gap: 0.0, clip_children: true, ..Default::default() });
        let tabs = bar(tree, tabbed, "FdTabs", 24.0, pk::TITLE_BOX);
        let graph = !fd.details && fd.graph.view != RgView::Preview;
        let tab_w = ((width - 18.0) / 3.0).clamp(36.0, 162.0);
        button(tree, tabs, "Tab_FdPreview", if narrow { "Preview" } else { "Attachment Preview" }, tab_w, active(!fd.details && !graph), state);
        button(tree, tabs, "Tab_FdGraph", &graph_panel::graph_tab(fd, narrow), tab_w, active(graph), state);
        button(tree, tabs, "Tab_FdState", &format!("{} (#{})", if narrow { "State" } else { "State & Details" }, fd.selected), tab_w, active(fd.details), state);
        let height = (height - 24.0).max(0.0);
        if fd.details { details(tree, tabbed, state, app, width, height); }
        else if graph { graph_panel::build(tree, tabbed, state, [width, height], w); }
        else { preview(tree, tabbed, state, report, width, height, None); }
    }
    root
}

fn splitter(tree: &mut UiTree, parent: UiNodeId, id: &str, h: f32) {
    node(tree, parent, id, UiStyle { width: Some(4.0), height: Some(h), fill_color: pk::LINE, corner_radius: 0.0, flex_shrink: 0.0, ..Default::default() });
}

pub(crate) fn frozen_banner(tree: &mut UiTree, viewport: UiNodeId, state: &EditorState, width: f32) {
    let fd = &state.tools.frame_dbg;
    let Some((event, pass)) = fd.current() else { return };
    let row = node(tree, viewport, "Banner_FrozenViewport", UiStyle { absolute_pos: Some([0.0, 0.0]), popup: true, width: Some(width),
        height: Some(28.0), direction: FlexDir::Row, align_items: Some(Align::Center), pad: Some([6.0, 0.0, 6.0, 0.0]), gap: 4.0,
        fill_color: with_alpha(hex(0x3B1724), 0.94), border_color: pk::PINK, border_width: 1.0, corner_radius: 0.0, ..Default::default() });
    caption(tree, row, "Banner_FrozenViewport::Label", &format!("❄ FROZEN BY FRAME DEBUGGER · Step {} / {} ({} · {})", fd.selected, fd.last(), pass.label, event.short_name),
        pk::PINK, None, FontKind::SansSemibold);
    button(tree, row, "Btn_FrozenResumeLive", "Resume Live", 86.0, Button::Normal, state);
}

pub(crate) fn attach_tooltip(tree: &mut UiTree, root: UiNodeId, state: &EditorState, [w, h]: [f32; 2]) -> bool {
    let fd = &state.tools.frame_dbg;
    if fd.menu.is_some() || fd.graph.menu.is_some() || state.open_menu != crate::state::OpenMenu::None { return false; }
    let id = state.hovered.as_str();
    let tip = if let Some(tip) = graph_panel::tooltip(state, id) { tip } else { match id {
        "Btn_FdRecapture" => "Recapture (F5)".into(),
        "Badge_FdGpuTiming" => {
            let Some(report) = fd.report() else { return false };
            let reason = match report.timing {
                Timing::Hardware { period_ns, .. } => format!("Timestamp period {period_ns:.2} ns · RenderPass boundaries"),
                Timing::Unsupported => "TimestampQuery unsupported".into(),
                Timing::Disabled => "TimestampQuery disabled by --no-gpu-timestamps".into(),
            };
            format!("{} ({}) · {reason}", report.adapter, report.backend)
        }
        "Tab_FdAttachColor0" if fd.attachment(Attachment::Color).is_none() => "Current pass writes Depth only".into(),
        "Tab_FdAttachDepth" if fd.attachment(Attachment::Depth).is_none() => "Current pass has no Depth attachment".into(),
        "Tab_FdAttachStencil" => if fd.attachment(Attachment::Stencil).is_some() { "Canvas mask depth (S)" } else { "Captured frame has no Canvas mask stencil" }.into(),
        "Btn_FdPickPixel" if fd.pixel_readiness().err() == Some("Cannot identify the Color0 target") => "TargetIdentityUnavailable".into(),
        "Chip_FdStage3D" => "Shadow + PBR".into(),
        "Chip_FdStagePost" => "SSAO / Bloom / Tonemap / Resolve".into(),
        "Chip_FdStage2D" => "Sprite / PixelPerfect / Canvas".into(),
        _ => {
            let name = if id.starts_with("FdPixelHistoryRow_") { format!("{id}::Pass") }
                else if id.starts_with("FdPassRow_") || id.starts_with("FdEventRow_") || id.starts_with("FdSubmitRow_") { format!("{id}::Label") }
                else { return false; };
            let Some((text, rect)) = tree.iter().find_map(|(_, n)| {
                if n.name != name { return None; }
                match &n.kind { WidgetKind::Label { text, .. } => Some((text, n.computed_rect)), _ => None }
            }) else { return false };
            if kit::measure(text, 11.0, FontKind::Sans) <= rect.width { return false; }
            text.clone()
        }
    }};
    let Some(anchor) = crate::workspace::find_rect(tree, id) else { return false };
    let width = (kit::measure(&tip, 11.0, FontKind::Sans) + 22.0).min(w - 8.0).max(20.0);
    if id.starts_with("FdPixelHistoryRow_") {
        let lines: Vec<_> = pixel_panel::wrap(&tip, (width - 10.0).max(1.0)).collect();
        let height = lines.len() as f32 * 18.0 + 8.0;
        let x = anchor.x.clamp(4.0, (w - width - 4.0).max(4.0));
        let y = if anchor.y + anchor.height + height + 3.0 < h { anchor.y + anchor.height + 3.0 } else { (anchor.y - height - 3.0).max(0.0) };
        let tooltip = node(tree, root, "FdTooltip", UiStyle { absolute_pos: Some([x, y]), popup: true, hit_test_transparent: true, width: Some(width),
            height: Some(height), padding: 4.0, gap: 0.0, corner_radius: 4.0, border_width: 1.0, border_color: pk::INPUT_BORDER, fill_color: CARD, ..Default::default() });
        for (index, line) in lines.iter().enumerate() { caption(tree, tooltip, format!("FdTooltip::Line_{index}"), line, pk::HI, Some(width - 10.0), FontKind::Sans); }
        return true;
    }
    let x = anchor.x.clamp(4.0, (w - width - 4.0).max(4.0));
    let y = if anchor.y + anchor.height + 26.0 < h { anchor.y + anchor.height + 3.0 } else { (anchor.y - 25.0).max(0.0) };
    let tooltip = node(tree, root, "FdTooltip", UiStyle { absolute_pos: Some([x, y]), popup: true, hit_test_transparent: true, width: Some(width), height: Some(22.0),
        padding: 4.0, corner_radius: 4.0, border_width: 1.0, border_color: pk::INPUT_BORDER, fill_color: CARD, direction: FlexDir::Row,
        align_items: Some(Align::Center), ..Default::default() });
    caption(tree, tooltip, "FdTooltip::Label", &tip, pk::HI, None, FontKind::Sans);
    true
}
