//! Run shared Canvas accessibility replay on the offscreen Player host.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use accesskit::{Node, NodeId, TreeUpdate};
use me_app::App;
use me_gpu::GpuDevice;
use me_scene::camera_follow_2d::begin_play_camera_follow_2d;
use me_ui_bridge::{CanvasA11y, CanvasRuntime, CanvasViewport};
use me_ui_bridge::canvas_a11y::replay::{CanvasA11yCallback, CanvasA11yCallbackTrace, CanvasA11yReplayReport};
use me_ui_bridge::canvas_a11y::replay::scrollbar::{ScrollbarReplayEdit, ScrollbarReplaySample, ScrollbarReplayTrace};
use me_ui_bridge::canvas_replay::{CanvasA11yReplay, CanvasA11yReplayEvent, CanvasA11yReplayFrame, CanvasEvent, parse_a11y_event_script};
use serde::{Deserialize, Serialize};

use crate::{begin_player_session, canvas::{PlayerCanvas, screen_reader_state}, create_output_parent, end_player_session, read_player_scene, restore_player_scene};
use crate::args::ScreenReaderReplay;
use crate::presentation::{HEADLESS_FORMAT, Presentation};
use crate::screen_reader_tree::window_tree;

#[derive(Deserialize)]
struct PlayerReplay {
    frames: Vec<HostFrame>,
}

#[derive(Deserialize)]
struct HostFrame {
    #[serde(default)]
    host: Vec<HostEvent>,
    #[serde(default)]
    before_input: String,
    #[serde(default)]
    input: String,
}

#[derive(Deserialize)]
enum HostEvent {
    WindowFocus(bool),
    SetViewport { size: [u32; 2], dpi: f32, content_origin_px: [f32; 2], client_origin_px: [f64; 2] },
    RefreshViewport,
    OpenScene(PathBuf),
    DestroyWindow,
    ScrollbarEdit(ScrollbarReplayEdit),
}

struct Frame {
    host: Vec<HostEvent>,
    before_input: Vec<CanvasA11yReplayEvent>,
    replay: CanvasA11yReplayFrame,
}

fn load_frames(path: &Path) -> Result<Vec<Frame>, String> {
    let source = std::fs::read_to_string(path).map_err(|err| format!("read Canvas screen reader script {}: {err}", path.display()))?;
    parse_frames(source.trim_start_matches('\u{feff}').trim_start(), path)
}

fn parse_frames(source: &str, path: &Path) -> Result<Vec<Frame>, String> {
    let Ok(script) = ron::from_str::<PlayerReplay>(source) else {
        return Ok(parse_a11y_event_script(source, path)?.into_iter().map(|replay| Frame { host: Vec::new(), before_input: Vec::new(), replay }).collect());
    };
    script.frames.into_iter().enumerate().map(|(index, frame)| {
        let before_input = parse_host_input(&frame.before_input, path, index)?;
        if !before_input.input.is_empty() { return Err(format!("Canvas screen reader host frame {} before_input accepts only A11y events", index + 1)); }
        Ok(Frame { host: frame.host, before_input: before_input.accessibility, replay: parse_host_input(&frame.input, path, index)? })
    }).collect()
}

fn parse_host_input(input: &str, path: &Path, index: usize) -> Result<CanvasA11yReplayFrame, String> {
    if input.trim().is_empty() { return Ok(CanvasA11yReplayFrame::default()); }
    let mut frames = parse_a11y_event_script(input, path)?;
    if frames.len() > 1 { return Err(format!("Canvas screen reader host frame {} must contain one shared input frame per phase", index + 1)); }
    Ok(frames.pop().unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screen_reader_replay_parses_shared_and_window_lifecycle_frames() {
        let path = Path::new("window-replay.ron");
        let shared = parse_frames("[A11y(Queue(1, Index(0), Click)), A11y(Dispatch)]", path).unwrap();
        assert_eq!(shared.len(), 2);
        assert_eq!(shared[0].replay.accessibility.len(), 1);
        let window = parse_frames(include_str!("../tests/replays/canvas-screen-reader-window.ron"), path).unwrap();
        assert_eq!(window.len(), 13);
        assert!(matches!(window[2].host.as_slice(), [HostEvent::WindowFocus(false)]));
        assert_eq!(window[10].before_input.len(), 2);
        assert!(matches!(window[12].host.as_slice(), [HostEvent::DestroyWindow]));
    }
}

#[derive(Serialize)]
struct Report {
    version: u32,
    frames: Vec<FrameReport>,
}

#[derive(Serialize)]
struct FrameReport {
    #[serde(flatten)]
    semantics: CanvasA11yReplayReport,
    #[serde(skip_serializing_if = "Option::is_none")]
    evidence: Option<FrameEvidence>,
}

#[derive(Serialize)]
struct FrameEvidence {
    tree_update: TreeUpdate,
    tree_diff: Option<TreeDiff>,
    callbacks: Vec<CanvasA11yCallback>,
    viewport: Option<ViewportEvidence>,
    client_origin_px: [f64; 2],
    scrollbar: Option<ScrollbarReplaySample>,
}

#[derive(Serialize)]
struct ViewportEvidence {
    slot_px: [f32; 4],
    target_size: [u32; 2],
    dpi: f32,
}

impl From<CanvasViewport> for ViewportEvidence {
    fn from(viewport: CanvasViewport) -> Self {
        let slot = viewport.window_slot;
        Self { slot_px: [slot.x, slot.y, slot.width, slot.height], target_size: viewport.target_size, dpi: viewport.dpi_scale }
    }
}

#[derive(Serialize)]
struct TreeDiff {
    changed: Vec<(NodeId, Node)>,
    removed: Vec<NodeId>,
    focus_before: NodeId,
    focus_after: NodeId,
}

impl TreeDiff {
    fn between(previous: &TreeUpdate, current: &TreeUpdate) -> Self {
        let before: HashMap<_, _> = previous.nodes.iter().map(|(id, node)| (*id, node)).collect();
        let after: HashSet<_> = current.nodes.iter().map(|(id, _)| *id).collect();
        let changed = current.nodes.iter().filter(|(id, node)| before.get(id).copied() != Some(node)).cloned().collect();
        let removed = previous.nodes.iter().filter_map(|(id, _)| (!after.contains(id)).then_some(*id)).collect();
        Self { changed, removed, focus_before: previous.focus, focus_after: current.focus }
    }
}

struct PlayerHost<'a> {
    app: &'a mut App,
    canvas: PlayerCanvas,
    presentation: Presentation,
    gpu: Arc<GpuDevice>,
    project: &'a Path,
    script_entry: Option<String>,
    open: bool,
    focused: bool,
    client_origin: [f64; 2],
    previous_tree: Option<TreeUpdate>,
}

impl PlayerHost<'_> {
    fn step(&mut self) {
        if self.open {
            self.canvas.tick_fixed_preparing_canvas(self.app, |app| { self.presentation.sync_canvas_mask_assets(app); });
        }
    }

    fn focus(&mut self, focused: bool) {
        if self.focused && !focused { self.canvas.focus_lost(self.app); }
        if !self.focused && focused { self.canvas.focus_gained(self.app); }
        self.focused = focused;
    }

    fn handle(&mut self, event: HostEvent) -> Result<(), String> {
        match event {
            HostEvent::WindowFocus(focused) => self.focus(focused),
            HostEvent::SetViewport { size, dpi, content_origin_px, client_origin_px } => {
                if !client_origin_px.into_iter().all(f64::is_finite) { return Err("invalid Canvas screen reader client origin".into()); }
                self.canvas.set_replay_viewport(self.app, size, dpi, content_origin_px)?;
                self.client_origin = client_origin_px;
            }
            HostEvent::RefreshViewport => {
                self.canvas.invalidate_view(&mut self.app.world);
                self.canvas.refresh(self.app);
            }
            HostEvent::OpenScene(path) => {
                let path = self.project.join(path);
                let scene = read_player_scene(&path)?;
                end_player_session(self.app);
                self.canvas.focus_lost(self.app);
                restore_player_scene(self.app, self.project, &path, &scene)?;
                begin_player_session(self.app, self.project, self.script_entry.clone())?;
                if self.focused { self.canvas.focus_gained(self.app); }
                self.presentation = Presentation::new(self.app, Arc::clone(&self.gpu), HEADLESS_FORMAT, self.project, None)?;
                me_scene::animation_2d::AnimationRuntime2D::dispatch_initial_events(&mut self.app.world);
                begin_play_camera_follow_2d(&mut self.app.world);
                self.canvas.refresh(self.app);
                self.open = true;
            }
            HostEvent::DestroyWindow => {
                self.focus(false);
                self.open = false;
                self.canvas.invalidate_view(&mut self.app.world);
                self.canvas.refresh(self.app);
            }
            HostEvent::ScrollbarEdit(edit) => {
                edit.apply(&mut self.app.world)?;
                self.canvas.refresh(self.app);
            }
        }
        Ok(())
    }

    fn sample(&mut self, reader: &mut CanvasA11y, replay: &mut CanvasA11yReplay) -> FrameReport {
        let runtime = self.app.world.resource::<CanvasRuntime>();
        let snapshot = reader.sync(runtime, &self.app.world, screen_reader_state(runtime, self.open, self.focused));
        let mut report = replay.finish_frame(snapshot, runtime);
        for node in &mut report.nodes {
            node.bounds[0] += self.client_origin[0];
            node.bounds[1] += self.client_origin[1];
        }
        let evidence = if self.app.world.contains_resource::<CanvasA11yCallbackTrace>() {
            let viewport = runtime.frame().view().map(|view| view.viewport.into());
            let tree = window_tree(Some(snapshot));
            let tree_diff = self.previous_tree.replace(tree.clone()).map(|previous| TreeDiff::between(&previous, &tree));
            let callbacks = self.app.world.resource_mut::<CanvasA11yCallbackTrace>().take();
            Some(FrameEvidence { tree_update: tree, tree_diff, callbacks, viewport, client_origin_px: self.client_origin,
                scrollbar: ScrollbarReplayTrace::sample(&mut self.app.world) })
        } else { None };
        FrameReport { semantics: report, evidence }
    }
}

pub fn run(app: &mut App, mut canvas: PlayerCanvas, presentation: Presentation, gpu: Arc<GpuDevice>, project: &Path, script_entry: Option<String>,
    warmup: u32, options: &ScreenReaderReplay) -> Result<(), String>
{
    let frames = load_frames(&options.script)?;
    canvas.redact_input_trace();
    if options.evidence {
        app.world.init_resource::<CanvasA11yCallbackTrace>();
        app.world.init_resource::<ScrollbarReplayTrace>();
    }
    let mut host = PlayerHost { app, canvas, presentation, gpu, project, script_entry, open: true, focused: true, client_origin: [0.0; 2], previous_tree: None };
    let mut reader = CanvasA11y::default();
    let mut replay = CanvasA11yReplay::default();
    let mut report = Report { version: 1, frames: Vec::with_capacity(frames.len() + 1) };
    for _ in 0..warmup { host.step(); }
    report.frames.push(host.sample(&mut reader, &mut replay));
    for frame in frames {
        for event in frame.host { host.handle(event)?; }
        let CanvasA11yReplayFrame { mut input, accessibility } = frame.replay;
        if input.iter().any(|event| matches!(event, CanvasEvent::FocusLost)) { host.focus(false); }
        if !host.open || !host.focused { input.retain(|event| matches!(event, CanvasEvent::Resize(..) | CanvasEvent::Dpi(_))); }
        let (open, focused) = (host.open, host.focused);
        if !frame.before_input.is_empty() {
            host.app.world.resource_scope(|world, mut runtime: me_ecs::Mut<CanvasRuntime>| {
                let state = screen_reader_state(&runtime, open, focused);
                replay.apply(&mut reader, &mut runtime, world, state, frame.before_input);
            });
        }
        host.canvas.apply_frame_with_a11y(host.app, input, 0.0, &[], None, |runtime, world| {
            let state = screen_reader_state(runtime, open, focused);
            replay.apply(&mut reader, runtime, world, state, accessibility);
        })?;
        host.step();
        report.frames.push(host.sample(&mut reader, &mut replay));
    }
    let output = &options.report;
    create_output_parent(output)?;
    let file = std::fs::File::create(output).map_err(|err| format!("create Canvas screen reader report {}: {err}", output.display()))?;
    serde_json::to_writer_pretty(file, &report).map_err(|err| format!("write Canvas screen reader report {}: {err}", output.display()))
}
