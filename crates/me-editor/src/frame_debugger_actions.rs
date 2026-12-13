use super::frame_debugger_graph_actions::{RgFocus, RgView};
use super::frame_debugger_pixel_history::PixelFocus;
use crate::state::{EditorState, FocusPanel, FocusedInput};
use me_app::App;
use me_ecs::Entity;
use me_gpu::{wgpu, GpuDevice};
use me_render::{EditorOverlayRenderer, SceneRenderer, frame_debugger::{FrameCaptureInput, FrameCaptureReport, PixelHistoryQuery, PixelHistoryReadback, PixelHistoryTarget}};
use std::collections::HashSet;
pub(crate) use super::frame_debugger_panel::FrameDebuggerUiState;
use winit::keyboard::KeyCode;

pub(crate) const PREVIEW_VIEW_ID: u32 = 6;
pub(crate) const PANEL: &str = "frame_debugger";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Target { #[default] Game, Scene }
impl Target {
    pub(crate) fn id(self) -> u32 { match self { Self::Game => 2, Self::Scene => 0 } }
    pub(crate) fn name(self) -> &'static str { match self { Self::Game => "Game", Self::Scene => "Scene" } }
    fn tab(self) -> &'static str { match self { Self::Game => "game_view", Self::Scene => "scene_view" } }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
#[repr(usize)]
pub(crate) enum Attachment { #[default] Color, Depth, Basis0, Basis1, Basis2, Stencil }

impl Attachment {
    pub(crate) const ALL: [Self; 6] = [Self::Color, Self::Depth, Self::Basis0, Self::Basis1, Self::Basis2, Self::Stencil];
    pub(crate) const LIGHTMAP: [(Self, &'static str, &'static str); 4] = [
        (Self::Color, "Tab_FdAttachColor0", "E_flat"),
        (Self::Basis0, "Tab_FdAttachBasis0", "E_B0"),
        (Self::Basis1, "Tab_FdAttachBasis1", "E_B1"),
        (Self::Basis2, "Tab_FdAttachBasis2", "E_B2"),
    ];
}
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Channel { #[default] Rgba, Rgb, R, G, B, A }
impl Channel {
    pub(crate) const ALL: [(Self, &'static str); 6] = [(Self::Rgba, "RGBA"), (Self::Rgb, "RGB"), (Self::R, "R"), (Self::G, "G"), (Self::B, "B"), (Self::A, "A")];
}
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Stage { #[default] All, Geometry, Post, TwoD }
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Status { #[default] Disabled, Armed, Frozen, Unavailable }
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Menu { Target, EmptyTarget, Channel }

#[derive(Clone, Copy, Default, PartialEq)]
pub(crate) struct PreviewOptions {
    pub(crate) attachment: Attachment, pub(crate) channel: Channel, pub(crate) exposure: f32,
    pub(crate) depth_linear: bool, pub(crate) depth_range: [f32; 2], pub(crate) checker: bool,
}

pub(crate) struct AttachmentInfo {
    pub(crate) name: String, pub(crate) size: [u32; 2], pub(crate) format: String, pub(crate) color_note: &'static str,
}
pub(crate) struct Event {
    pub(crate) pass: usize, pub(crate) kind: String, pub(crate) short_name: String, pub(crate) stage: String,
    pub(crate) pipeline: String, pub(crate) cpu_us: f64, pub(crate) entity: Option<Entity>, pub(crate) source_name: String,
    pub(crate) source: Vec<String>, pub(crate) pipeline_state: Vec<String>, pub(crate) bindings: Vec<String>,
}
pub(crate) struct Pass {
    pub(crate) submit: usize, pub(crate) label: String, pub(crate) graph: Option<String>, pub(crate) range: std::ops::Range<usize>,
    pub(crate) attachments: [Option<AttachmentInfo>; Attachment::ALL.len()], pub(crate) gpu_ms: Option<f64>, pub(crate) reads: Vec<String>, pub(crate) writes: Vec<String>,
}
pub(crate) enum Timing { Hardware { period_ns: f32, total_ms: Option<f64> }, Unsupported, Disabled }
pub(crate) struct Report {
    pub(crate) target_size: [u32; 2], pub(crate) adapter: String, pub(crate) backend: String, pub(crate) timing: Timing, pub(crate) cpu_us: f64,
    pub(crate) culled: usize, pub(crate) slots_per_page: u32, pub(crate) submits: Vec<String>, pub(crate) passes: Vec<Pass>, pub(crate) events: Vec<Event>,
}

pub(crate) trait FrozenCapture {
    fn owning_group(&self, _: Entity) -> Option<Entity> { None }
    fn report(&self) -> &Report;
    fn shared_report(&self) -> Option<&FrameCaptureReport> { None }
    fn lod_plan(&self) -> Option<&me_render::LodViewPlan> { None }
    fn lod_hud(&self) -> Option<crate::lod_viewport::LodHudContext> { None }
    fn retains_sprite_bindings(&self) -> bool { false }
    fn resources_valid(&self, renderer: &SceneRenderer) -> bool;
    fn replay(&mut self, gpu: &GpuDevice, renderer: &mut SceneRenderer, overlay: &mut EditorOverlayRenderer, step: usize, options: PreviewOptions) -> Result<wgpu::TextureView, String>;
    fn capture_id(&self) -> Option<u64> { None }
    fn pixel_history_target(&self, _step: usize) -> Option<PixelHistoryTarget> { None }
    fn read_pixel_history(&self, _gpu: &GpuDevice, _renderer: &mut SceneRenderer, _overlay: &EditorOverlayRenderer, _query: PixelHistoryQuery) -> Result<PixelHistoryReadback, String> {
        Err("Pixel history unavailable".into())
    }
}

pub(crate) type Capture = for<'a> fn(FrameCaptureInput<'a>) -> Result<Box<dyn FrozenCapture>, String>;

pub(super) struct RecaptureStep { submit: usize, label: String, occurrence: usize, offset: usize }

impl RecaptureStep {
    fn from_frame(fd: &FrameDebuggerUiState) -> Option<Self> {
        let (event, pass) = fd.current()?;
        let occurrence = fd.report()?.passes[..event.pass].iter().filter(|p| p.submit == pass.submit && p.label == pass.label).count();
        Some(Self { submit: pass.submit, label: pass.label.clone(), occurrence, offset: fd.selected.saturating_sub(pass.range.start) })
    }
    fn resolve(&self, report: &Report) -> Option<usize> {
        let pass = report.passes.iter().filter(|p| p.submit == self.submit && p.label == self.label).nth(self.occurrence)?;
        (!pass.range.is_empty()).then(|| pass.range.start + self.offset.min(pass.range.len() - 1))
    }
}

impl FrameDebuggerUiState {
    pub(crate) fn report(&self) -> Option<&Report> { self.session.as_ref().map(|session| session.report()) }
    pub(crate) fn current(&self) -> Option<(&Event, &Pass)> {
        let report = self.report()?;
        let event = report.events.get(self.selected)?;
        Some((event, report.passes.get(event.pass)?))
    }
    pub(crate) fn world_quad_event(&self) -> Option<&me_render::frame_debugger::FrameDebugEvent> {
        use me_render::frame_debugger::EventSourceSummary;
        let event = self.session.as_ref()?.shared_report()?.events.get(self.selected)?;
        matches!(&event.source, EventSourceSummary::QuadBatch { space, .. } if space == "World").then_some(event)
    }
    pub(crate) fn last(&self) -> usize { self.report().map_or(0, |r| r.events.len().saturating_sub(1)) }
    pub(crate) fn live_size(&self) -> [u32; 2] { self.target_size[usize::from(self.target == Target::Scene)] }
    pub(crate) fn frozen(&self, id: u32) -> bool { self.status == Status::Frozen && self.target.id() == id }
    pub(crate) fn attachment(&self, attachment: Attachment) -> Option<&AttachmentInfo> {
        if attachment == Attachment::Stencil {
            return self.report()?.passes.iter().find_map(|pass| pass.attachments[attachment as usize].as_ref());
        }
        self.current()?.1.attachments[attachment as usize].as_ref()
    }
    pub(crate) fn set_step(&mut self, step: usize) {
        let changed = self.selected != step.min(self.last());
        self.selected = step.min(self.last());
        self.pixel_history.clear_reveal();
        if changed { self.pixel_history.cancel_pick(); self.pixel_history.presented = None; }
        super::frame_debugger_graph_actions::sync_frame_step(self);
        if let Some((pass, submit)) = self.current().map(|(e, p)| (e.pass, p.submit)) {
            self.collapsed.remove(&pass);
            self.collapsed_submits.remove(&submit);
        }
        self.reveal.set(true);
        if changed || self.preview.is_none() {
            self.details_scroll.set(0.0);
            self.pan = [0.0; 2];
            self.refresh_attachment();
        }
    }
    fn refresh_attachment(&mut self) {
        self.options.attachment = if self.attachment(self.preferred).is_some() { self.preferred }
            else if self.attachment(Attachment::Depth).is_some() { Attachment::Depth } else { Attachment::Color };
        self.preview_dirty = true;
    }
    fn prefer(&mut self, attachment: Attachment) {
        if self.attachment(attachment).is_some() && self.preferred != attachment {
            self.pixel_history.cancel_pick();
            self.pixel_history.presented = None;
            self.preferred = attachment;
            self.menu = None;
            self.pan = [0.0; 2];
            self.refresh_attachment();
        }
    }
    pub(crate) fn accept(&mut self, session: Box<dyn FrozenCapture>) -> Result<(), String> {
        let report = session.report();
        let last = report.events.len().checked_sub(1).ok_or("Capture did not encode a draw or clear")?;
        if report.passes.iter().any(|p| p.submit >= report.submits.len() || p.range.start > p.range.end || p.range.end > report.events.len())
            || report.events.iter().enumerate().any(|(id, e)| report.passes.get(e.pass).is_none_or(|p| !p.range.contains(&id))) {
            return Err("Capture returned an invalid pass range".into());
        }
        let step = self.recapture.take().and_then(|bookmark| bookmark.resolve(report)).unwrap_or(last);
        self.graph.reset_capture();
        self.pixel_history.reset_capture();
        self.collapsed.clear();
        self.collapsed_submits.clear();
        self.session = Some(session);
        self.status = Status::Frozen;
        self.set_step(step);
        Ok(())
    }
    fn search_changed(&mut self) { self.tree_scroll.set(0.0); self.reveal.set(false); self.graph.jumped_event = None; self.pixel_history.clear_reveal(); }
    pub(crate) fn insert_search(&mut self, text: &str) {
        let text: String = text.chars().filter(|c| !c.is_control()).collect();
        self.search.insert_str(self.search_cursor, &text);
        self.search_cursor += text.len();
        self.search_changed();
    }
    fn move_search(&mut self, right: bool) {
        if right { self.search_cursor += self.search[self.search_cursor..].chars().next().map_or(0, char::len_utf8); }
        else if let Some((offset, _)) = self.search[..self.search_cursor].char_indices().next_back() { self.search_cursor = offset; }
    }
}

impl EditorState {
    pub(crate) fn open_frame_debugger(&mut self) {
        if self.dock.maximized.as_ref().is_some_and(|tab| tab.id != PANEL) { self.dock.maximized = None; }
        self.open_dock_panel(PANEL, "Frame Debugger", &["profiler", "console", "project"]);
        if self.game_input.captured { self.release_game_input(); }
        self.focus_panel = FocusPanel::FrameDebugger;
    }

    fn clear_frame_debug_input(&mut self) {
        self.last_click = None;
        if matches!(self.focused_input, FocusedInput::FrameDebugSearch | FocusedInput::FrameDebugGraphSearch) {
            self.focused_input = FocusedInput::None;
            self.ime_preedit.clear();
        }
    }

    pub(crate) fn arm_frame_debugger(&mut self) {
        if self.tools.frame_dbg.status == Status::Armed { return; }
        self.clear_frame_debug_input();
        let fd = &mut self.tools.frame_dbg;
        fd.recapture = RecaptureStep::from_frame(fd);
        fd.graph.reset_capture();
        fd.pixel_history.reset_capture();
        fd.session = None;
        fd.preview = None;
        fd.error = None;
        fd.notice = None;
        fd.menu = None;
        fd.status = Status::Armed;
        fd.missed_frames = 0;
        if self.is_playing && fd.pre_debug_paused.is_none() {
            fd.pre_debug_paused = Some(self.is_paused);
            fd.auto_paused = !self.is_paused;
            self.set_play_paused(true);
        }
    }

    fn restore_debug_pause(&mut self) {
        let fd = &mut self.tools.frame_dbg;
        let resume = fd.pre_debug_paused.take() == Some(false) && self.is_playing && !fd.user_overrode_pause;
        fd.auto_paused = false;
        fd.user_overrode_pause = false;
        if resume { self.set_play_paused(false); }
    }

    pub(crate) fn close_frame_debugger(&mut self, reason: Option<&str>) {
        if self.tools.frame_dbg.status == Status::Disabled && reason.is_some() { return; }
        self.restore_debug_pause();
        self.clear_frame_debug_input();
        let fd = &mut self.tools.frame_dbg;
        fd.status = Status::Disabled;
        fd.graph.reset_capture();
        fd.pixel_history.reset_capture();
        fd.session = None;
        fd.preview = None;
        fd.preview_dirty = false;
        fd.menu = None;
        fd.error = None;
        fd.recapture = None;
        fd.notice = reason.map(str::to_owned);
        if let Some(reason) = reason { self.log("INFO", format!("Frame Debugger capture closed ({reason}); live viewport restored")); }
    }

    pub(crate) fn frame_debug_unavailable(&mut self, error: Option<String>) {
        self.restore_debug_pause();
        self.clear_frame_debug_input();
        let fd = &mut self.tools.frame_dbg;
        fd.status = Status::Unavailable;
        fd.graph.reset_capture();
        fd.pixel_history.reset_capture();
        fd.session = None;
        fd.preview = None;
        fd.preview_dirty = false;
        fd.menu = None;
        fd.error = error;
    }

    pub(crate) fn frame_debug_missed(&mut self) {
        let fd = &mut self.tools.frame_dbg;
        if fd.status != Status::Armed { return; }
        fd.missed_frames += 1;
        if fd.missed_frames >= 3 { self.frame_debug_unavailable(None); }
    }

    pub(crate) fn frame_debug_pause_override(&mut self) {
        let fd = &mut self.tools.frame_dbg;
        if fd.pre_debug_paused.is_some() { fd.user_overrode_pause = true; fd.auto_paused = false; }
    }

    fn set_debug_target(&mut self, target: Target) {
        if self.tools.frame_dbg.target != target {
            self.tools.frame_dbg.target = target;
            if self.tools.frame_dbg.status != Status::Disabled {
                if self.tools.frame_dbg.status == Status::Armed { self.tools.frame_dbg.missed_frames = 0; }
                else { self.arm_frame_debugger(); }
            }
        }
    }
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App, double: bool) -> bool {
    if super::frame_debugger_graph_actions::command(name, state, double) {
        if matches!(name, "Tab_FdGraph" | "Tab_FdViewGraph" | "Tab_FdViewSplit" | "Btn_FdOpenInGraph") {
            let history = &mut state.tools.frame_dbg.pixel_history;
            history.cancel_pick();
            history.focus = PixelFocus::None;
        }
        return true;
    }
    let was_live = state.game_live();
    let fd = &mut state.tools.frame_dbg;
    match name {
        "Win_FrameDebugger" => state.open_frame_debugger(),
        "Btn_FdToggleEnable" if fd.status != Status::Disabled => state.close_frame_debugger(None),
        "Btn_FdToggleEnable" | "Btn_FdEmptyCapture" | "Btn_FdCaptureAgain" => state.arm_frame_debugger(),
        "Btn_FdRecapture" | "Btn_FdResizeCapture" | "Btn_FdRgRecaptureV2" => {
            if matches!(fd.status, Status::Frozen | Status::Unavailable) { state.arm_frame_debugger(); }
        }
        "Btn_FrozenResumeLive" | "Btn_FdCancel" => state.close_frame_debugger(None),
        "Btn_FdDismissInvalidated" => fd.notice = None,
        "Drop_FdTargetViewport" | "Drop_FdEmptyTarget" => {
            let menu = if name == "Drop_FdTargetViewport" { Menu::Target } else { Menu::EmptyTarget };
            fd.menu = (fd.menu != Some(menu)).then_some(menu);
        }
        "Drop_FdChannel" => fd.menu = (fd.menu != Some(Menu::Channel)).then_some(Menu::Channel),
        "FdTargetGame" | "FdTargetScene" | "Btn_FdSwitchTarget" => {
            fd.menu = None;
            state.set_debug_target(if name == "FdTargetGame" { Target::Game } else { Target::Scene });
        }
        "Btn_FdOpenTargetViewport" => {
            let target = fd.target;
            state.dock.maximized = None;
            state.open_dock_panel(target.tab(), target.name(), &[if target == Target::Game { "scene_view" } else { "game_view" }]);
            state.arm_frame_debugger();
        }
        "Input_FdSearch" => { state.focused_input = FocusedInput::FrameDebugSearch; fd.search_cursor = fd.search.len(); fd.graph.focus = super::frame_debugger_graph_actions::RgFocus::Tree; }
        "Chip_FdStageAll" | "Chip_FdStage3D" | "Chip_FdStagePost" | "Chip_FdStage2D" => {
            fd.stage = match name { "Chip_FdStage3D" => Stage::Geometry, "Chip_FdStagePost" => Stage::Post, "Chip_FdStage2D" => Stage::TwoD, _ => Stage::All };
            fd.search_changed();
        }
        "Btn_FdStepFirst" => fd.set_step(0),
        "Btn_FdStepPrev" => fd.set_step(fd.selected.saturating_sub(1)),
        "Btn_FdStepNext" => fd.set_step(fd.selected.saturating_add(1)),
        "Btn_FdStepLast" => fd.set_step(fd.last()),
        "Tab_FdAttachColor0" => fd.prefer(Attachment::Color),
        "Tab_FdAttachDepth" => fd.prefer(Attachment::Depth),
        "Tab_FdAttachStencil" => fd.prefer(Attachment::Stencil),
        "Tab_FdAttachBasis0" => fd.prefer(Attachment::Basis0),
        "Tab_FdAttachBasis1" => fd.prefer(Attachment::Basis1),
        "Tab_FdAttachBasis2" => fd.prefer(Attachment::Basis2),
        "Btn_FdExposureReset" => { fd.options.exposure = 0.0; fd.preview_dirty = true; }
        "Btn_FdDepthAuto" | "Btn_FdDepthLinear" => { fd.options.depth_linear = name.ends_with("Linear"); fd.preview_dirty = true; }
        "Btn_FdToggleCheckerBg" => {
            if !matches!(fd.options.attachment, Attachment::Depth | Attachment::Stencil) && fd.options.channel == Channel::Rgba {
                fd.options.checker = !fd.options.checker;
            }
        }
        "Btn_FdZoomFit" | "Btn_FdZoom1To1" => { fd.zoom_pixel = name.ends_with("1To1"); fd.pan = [0.0; 2]; }
        "Btn_FdPickPixel" => { fd.begin_pixel_pick(); }
        "Tab_FdImage" | "Tab_FdPixelHistory" => {
            fd.pixel_history.cancel_pick();
            fd.pixel_history.page = name == "Tab_FdPixelHistory";
            fd.pixel_history.focus = PixelFocus::None;
        }
        "Tab_FdPreview" | "Tab_FdState" => {
            fd.details = name == "Tab_FdState";
            fd.graph.focus = if fd.details { RgFocus::State } else { RgFocus::Tree };
            if !fd.details { fd.graph.view = RgView::Preview; }
            else { fd.pixel_history.cancel_pick(); fd.pixel_history.focus = PixelFocus::None; }
        }
        "Btn_FdPingEntity" => {
            if let Some(entity) = fd.current().and_then(|(e, _)| e.entity).filter(|&e| app.world.get_entity(e).is_ok()) { state.select_entity(Some(entity), app); }
        }
        _ => {
            if let Some(index) = index(name, "Btn_FdPingQuad_") {
                let entity = fd.world_quad_event().and_then(|event| event.quad_sources.get(index))
                    .filter(|span| span.entity_bits != 0).and_then(|span| Entity::try_from_bits(span.entity_bits));
                if let Some(entity) = entity.filter(|&e| app.world.get_entity(e).is_ok()) { state.select_entity(Some(entity), app); }
            } else if let Some(channel) = name.strip_prefix("Btn_FdChan").and_then(|name| Channel::ALL.iter().find(|(_, label)| *label == name)) {
                fd.options.channel = channel.0; fd.preview_dirty = true; fd.menu = None;
            } else if let Some(id) = index(name, "FdPixelHistoryRow_") { fd.jump_pixel_history(id); }
            else if let Some(id) = index(name, "FdEventRow_") { fd.set_step(id); }
            else if let Some(id) = index(name, "FdPassRow_") {
                fd.pixel_history.clear_reveal();
                if double { toggle(&mut fd.collapsed, id); fd.reveal.set(false); }
                else if let Some(step) = fd.report().and_then(|r| r.passes.get(id)).filter(|p| !p.range.is_empty()).map(|p| p.range.end - 1) {
                    let collapsed = fd.collapsed.contains(&id);
                    fd.set_step(step);
                    if collapsed { fd.collapsed.insert(id); fd.reveal.set(false); }
                }
            } else if let Some(id) = index(name, "FdFoldPass_") { fd.pixel_history.clear_reveal(); toggle(&mut fd.collapsed, id); }
            else if let Some(id) = index(name, "FdSubmitRow_") { fd.pixel_history.clear_reveal(); toggle(&mut fd.collapsed_submits, id); }
            else { return false; }
        }
    }
    if was_live != state.game_live() { state.sync_game_lifecycle(app); }
    true
}

fn index(name: &str, prefix: &str) -> Option<usize> { name.strip_prefix(prefix)?.parse().ok() }
fn toggle(values: &mut HashSet<usize>, id: usize) { if !values.remove(&id) { values.insert(id); } }

pub(crate) fn slider(id: &str, t: f32, fd: &mut FrameDebuggerUiState) -> bool {
    match id {
        "Slider_FdStep" => fd.set_step((t * fd.last() as f32).round() as usize),
        "Slider_FdExposure" => { fd.options.exposure = ((t * 12.0 - 6.0) * 10.0).round() / 10.0; fd.preview_dirty = true; }
        "Slider_FdDepthMin" => { fd.options.depth_range[0] = t.min(fd.options.depth_range[1] - 0.001); fd.preview_dirty = true; }
        "Slider_FdDepthMax" => { fd.options.depth_range[1] = t.max(fd.options.depth_range[0] + 0.001); fd.preview_dirty = true; }
        _ => return false,
    }
    true
}

pub(crate) fn search_key(code: Option<KeyCode>, state: &mut EditorState) -> bool {
    let fd = &mut state.tools.frame_dbg;
    match code {
        Some(KeyCode::Escape) => { fd.search.clear(); fd.search_cursor = 0; fd.search_changed(); }
        Some(KeyCode::Enter | KeyCode::NumpadEnter) => {}
        Some(KeyCode::ArrowLeft) => { fd.move_search(false); return true; }
        Some(KeyCode::ArrowRight) => { fd.move_search(true); return true; }
        Some(KeyCode::Backspace) => {
            let end = fd.search_cursor;
            fd.move_search(false);
            fd.search.drain(fd.search_cursor..end);
            fd.search_changed();
            return true;
        }
        _ => return false,
    }
    state.focused_input = FocusedInput::None;
    state.ime_preedit.clear();
    true
}

pub(crate) fn key(code: KeyCode, state: &mut EditorState, ctrl: bool, shift: bool, alt: bool) -> bool {
    if state.focused_input == FocusedInput::None && state.tools.frame_dbg.pixel_key(code, ctrl, shift, alt) { return true; }
    if super::frame_debugger_graph_actions::key(code, state, ctrl, shift, alt) { return true; }
    let fd = &mut state.tools.frame_dbg;
    match code {
        KeyCode::F5 if !ctrl && !shift && !alt => state.arm_frame_debugger(),
        KeyCode::ArrowLeft | KeyCode::ArrowRight if alt => {
            fd.pixel_history.clear_reveal();
            if let Some(id) = fd.current().map(|(e, _)| e.pass) {
                if code == KeyCode::ArrowLeft { fd.collapsed.insert(id); } else { fd.collapsed.remove(&id); fd.reveal.set(true); }
            }
        }
        KeyCode::Home | KeyCode::BracketLeft if ctrl || code == KeyCode::Home => fd.set_step(0),
        KeyCode::End | KeyCode::BracketRight if ctrl || code == KeyCode::End => fd.set_step(fd.last()),
        KeyCode::PageUp | KeyCode::PageDown | KeyCode::BracketLeft | KeyCode::BracketRight if shift || matches!(code, KeyCode::PageUp | KeyCode::PageDown) => {
            if let Some((event, _)) = fd.current() {
                let step = if matches!(code, KeyCode::PageUp | KeyCode::BracketLeft) { -1 } else { 1 };
                if let Some(id) = event.pass.checked_add_signed(step).and_then(|i| fd.report()?.passes.get(i)).filter(|p| !p.range.is_empty()).map(|p| p.range.end - 1) { fd.set_step(id); }
            }
        }
        KeyCode::BracketLeft | KeyCode::ArrowLeft | KeyCode::ArrowUp => fd.set_step(fd.selected.saturating_sub(1)),
        KeyCode::BracketRight | KeyCode::ArrowRight | KeyCode::ArrowDown => fd.set_step(fd.selected.saturating_add(1)),
        KeyCode::KeyS if !ctrl && !alt && !shift && fd.attachment(Attachment::Stencil).is_some() => {
            fd.prefer(Attachment::Stencil);
            fd.details = false;
            fd.graph.focus = RgFocus::Tree;
            if fd.graph.view == RgView::Graph { fd.graph.view = RgView::Preview; }
        }
        KeyCode::KeyC | KeyCode::KeyD if !ctrl && !alt && !shift => {
            if fd.attachment(Attachment::Color).is_some() && (fd.attachment(Attachment::Depth).is_some()
                || code == KeyCode::KeyC && fd.options.attachment == Attachment::Stencil) {
                fd.prefer(if code == KeyCode::KeyC { Attachment::Color } else { Attachment::Depth });
            }
        }
        _ => return false,
    }
    true
}


#[cfg(test)]
#[path = "frame_debugger_actions_tests.rs"]
mod tests;
#[cfg(test)]
#[path = "frame_debugger_capture_input_tests.rs"]
mod capture_input_tests;
