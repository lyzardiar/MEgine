//! No-window host for the shared Canvas screen reader replay protocol.

#[cfg(test)]
mod tests;

use crate::{controls::EditorInputController, game_input::{GameViewportMetrics, GameWheelTrace}, screen_reader::EditorScreenReader, state::{ActiveModal, EditorState, FocusPanel}};
use me_app::App;
use me_gpu::{GpuDevice, GpuDeviceConfig, wgpu};
use me_platform::{GamepadId, GamepadState};
use me_project::ProjectError;
use me_ui::{DockTab, UiRect, UiTree, WidgetKind};
use me_ui_bridge::{CanvasMaskAssets, CanvasNavOutput, CanvasRuntime, CanvasWheelDelta, canvas_replay::{CanvasA11yReplay, CanvasA11yReplayEvent, CanvasA11yReplayFrame, CanvasEvent, KeyPhase, parse_a11y_event_script}};
use me_ui_bridge::canvas_a11y::replay::CanvasA11yCallbackTrace;
use me_ui_bridge::canvas_a11y::replay::scrollbar::{ScrollbarReplayEdit, ScrollbarReplayTrace};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::{HashMap, HashSet}, ffi::OsString, path::{Path, PathBuf}, sync::Arc};

pub(crate) struct Options {
    script: PathBuf,
    pub(crate) report: PathBuf,
    size: [u32; 2],
    render_scale: Option<f32>,
    evidence: bool,
}

impl Options {
    pub(crate) fn new(args: &[OsString], script: PathBuf, report: PathBuf) -> me_project::Result<Self> {
        let error = |message| ProjectError::new("InvalidArgument", message);
        if !script.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("ron")) || !report.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("json")) {
            return Err(error("Canvas screen reader replay requires a RON script and a JSON report"));
        }
        let dimension = |flag: &str, default| {
            let Some(index) = args.iter().position(|arg| arg == flag) else { return Ok(default); };
            if args[index + 1..].iter().any(|arg| arg == flag) { return Err(error("duplicate screen reader viewport dimension")); }
            args.get(index + 1).and_then(|value| value.to_str()?.parse::<u32>().ok()).filter(|value| (1..=16384).contains(value))
                .ok_or_else(|| error("Canvas screen reader viewport dimensions must be positive integers up to 16384"))
        };
        let flag = "--canvas-screen-reader-render-scale";
        let render_scale = if let Some(index) = args.iter().position(|arg| arg == flag) {
            if args[index + 1..].iter().any(|arg| arg == flag) { return Err(error("duplicate screen reader render scale")); }
            Some(args.get(index + 1).and_then(|value| value.to_str()?.parse::<f32>().ok()).filter(|scale| (0.5..=2.0).contains(scale))
                .ok_or_else(|| error("Canvas screen reader render scale must be between 0.5 and 2.0"))?)
        } else { None };
        Ok(Self { script, report, size: [dimension("--width", 1280)?, dimension("--height", 720)?], render_scale,
            evidence: args.iter().any(|arg| arg == "--canvas-screen-reader-evidence") })
    }
}

#[derive(Deserialize)]
struct PlayerReplay { frames: Vec<HostFrame> }

#[derive(Deserialize)]
struct EditorReplay { frames: Vec<HostFrame> }

#[derive(Deserialize)]
struct HostFrame {
    #[serde(default)]
    host: Vec<HostEvent>,
    #[serde(default)]
    before_input: String,
    #[serde(default)]
    input: String,
}

struct Frame {
    host: Vec<HostEvent>,
    before_input: Vec<CanvasA11yReplayEvent>,
    input: CanvasA11yReplayFrame,
}

#[derive(Deserialize)]
enum HostEvent {
    WindowFocus(bool),
    SetViewport { size: [u32; 2], dpi: f32, content_origin_px: [f32; 2], client_origin_px: [f64; 2] },
    RefreshViewport,
    OpenScene(PathBuf),
    DestroyWindow,
    Play,
    Stop,
    Pause(bool),
    FrameDebugger(bool),
    GameVisible(bool),
    Capture(bool),
    CtrlPanel(u8),
    SceneClick([f32; 2]),
    AppendSceneName(String),
    CtrlSave,
    Modal(bool),
    ScrollbarEdit(ScrollbarReplayEdit),
}

fn load(path: &Path) -> Result<Vec<Frame>, String> {
    let source = std::fs::read_to_string(path).map_err(|error| format!("read {}: {error}", path.display()))?;
    let source = source.trim_start_matches('\u{feff}').trim_start();
    let frames = match ron::from_str::<EditorReplay>(source).map(|script| script.frames).or_else(|_| ron::from_str::<PlayerReplay>(source).map(|script| script.frames)) {
        Ok(frames) => frames,
        Err(_) => return Ok(parse_a11y_event_script(source, path)?.into_iter().map(|input| Frame { host: Vec::new(), before_input: Vec::new(), input }).collect()),
    };
    frames.into_iter().enumerate().map(|(index, frame)| {
        let parse_input = |input: &str| {
            let mut frames = if input.trim().is_empty() { Vec::new() } else { parse_a11y_event_script(input, path)? };
            if frames.len() > 1 { return Err(format!("Canvas screen reader host frame {} must contain one shared input frame per phase", index + 1)); }
            Ok(frames.pop().unwrap_or_default())
        };
        let before_input = parse_input(&frame.before_input)?;
        if !before_input.input.is_empty() { return Err(format!("Canvas screen reader host frame {} before_input accepts only A11y events", index + 1)); }
        Ok(Frame { host: frame.host, before_input: before_input.accessibility, input: parse_input(&frame.input)? })
    }).collect()
}

pub(crate) fn run(app: &mut App, state: &mut EditorState, options: &Options) -> Result<(), String> {
    let commands = load(&options.script)?;
    if let Some(scale) = options.render_scale { app.world.resource_mut::<me_render::RenderPipelineAsset>().render_scale = scale; }
    if options.evidence {
        app.world.init_resource::<CanvasA11yCallbackTrace>();
        app.world.init_resource::<GameWheelTrace>();
        app.world.init_resource::<ScrollbarReplayTrace>();
    }
    let mut replay = Replay {
        app, state, reader: EditorScreenReader::default(), playback: CanvasA11yReplay::default(), size: options.size,
        origin: [0.0; 2], client_origin: [0.0; 2], dpi: 1.0, foreground: true, pads: GamepadState::default(), assets: None, tree: UiTree::new(), previous_tree: None, shell_actions: Vec::new(),
    };
    replay.start();
    let mut frames = Vec::with_capacity(commands.len() + 1);
    replay.layout()?;
    frames.push(replay.sample()?);
    for frame in commands {
        for event in frame.host {
            replay.host_event(event)?;
            replay.layout()?;
        }
        replay.frame(frame.before_input, frame.input)?;
        replay.layout()?;
        frames.push(replay.sample()?);
    }
    let report = json!({ "version": 1, "frames": frames });
    if let Some(parent) = options.report.parent().filter(|path| !path.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    let json = serde_json::to_vec_pretty(&report).map_err(|error| error.to_string())?;
    std::fs::write(&options.report, json).map_err(|error| error.to_string())?;
    println!("Canvas screen reader report {} ({} frames)", options.report.display(), frames.len());
    Ok(())
}

struct MaskAssets {
    renderer: me_render::SceneRenderer,
    sprites: Option<Result<me_render::sprite_assets::SpriteAssets, String>>,
}

struct Replay<'a> {
    app: &'a mut App,
    state: &'a mut EditorState,
    reader: EditorScreenReader,
    playback: CanvasA11yReplay,
    size: [u32; 2],
    origin: [f32; 2],
    client_origin: [f64; 2],
    dpi: f32,
    foreground: bool,
    pads: GamepadState,
    assets: Option<MaskAssets>,
    tree: UiTree,
    previous_tree: Option<accesskit::TreeUpdate>,
    shell_actions: Vec<Value>,
}

impl Replay<'_> {
    fn start(&mut self) {
        self.state.enter_play_mode(self.app);
        self.state.game_window_focus(self.app, self.foreground);
        self.state.focus_panel = FocusPanel::Game;
        self.state.game_input.captured = self.foreground;
    }

    fn slot(&self) -> UiRect {
        UiRect { x: self.origin[0], y: self.origin[1], width: self.size[0] as f32, height: self.size[1] as f32 }
    }

    fn layout(&mut self) -> Result<(), String> {
        let needs_masks = self.app.world.query::<(&me_scene::UiMask, &me_scene::UiImage)>().iter(&self.app.world)
            .any(|(mask, image)| mask.enabled && (image.sprite_guid.is_some() || !image.sprite_path.is_empty()));
        if needs_masks && self.assets.is_none() {
            let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).map_err(|error| error.to_string())?;
            let renderer = me_render::SceneRenderer::new(Arc::clone(&gpu), wgpu::TextureFormat::Rgba8UnormSrgb);
            self.assets = Some(MaskAssets { renderer, sprites: None });
        }
        if let Some(assets) = &mut self.assets {
            CanvasMaskAssets::sync(&mut self.app.world, &mut assets.renderer, &mut assets.sprites, &self.state.project_root);
        }
        self.app.world.insert_resource(GameViewportMetrics { texture_limit: 16384, dpi_scale: self.dpi });
        self.state.sync_game_lifecycle(self.app);
        let theme = crate::theme_ext::build_ide_theme();
        let width = (self.origin[0] + self.size[0] as f32).max(1280.0);
        let height = (self.origin[1] + self.size[1] as f32).max(720.0);
        let mut tree = crate::workspace::build_editor_ui_tree(&theme, self.app, self.state, width, height);
        let slot = place_game_viewport(&mut tree, self.slot());
        self.state.sync_game_slot(self.app, slot);
        self.reader.refresh(self.state, self.app, Some(&tree), self.foreground);
        self.tree = tree;
        Ok(())
    }

    fn sample(&mut self) -> Result<Value, String> {
        let canvas = self.app.world.resource::<CanvasRuntime>();
        let mut report = self.playback.finish_frame(self.reader.snapshot(), canvas);
        for node in &mut report.nodes {
            node.bounds[0] += self.client_origin[0];
            node.bounds[1] += self.client_origin[1];
        }
        let tree = self.reader.tree().ok_or("Editor shell tree unavailable")?;
        let anchor = super::screen_reader::game_node(&self.tree).map(|id| accesskit::NodeId(id.to_raw_u64()));
        let attached = anchor.and_then(|anchor| tree.nodes.iter().find(|(id, _)| *id == anchor)).is_some_and(|(_, game)| {
            game.children().iter().any(|id| me_ui_bridge::CanvasA11ySnapshot::owns_id(*id))
        });
        let mut value = serde_json::to_value(report).map_err(|error| error.to_string())?;
        let shell_focus = (!me_ui_bridge::CanvasA11ySnapshot::owns_id(tree.focus)).then(|| {
            tree.nodes.iter().find(|(id, _)| *id == tree.focus).and_then(|(_, node)| node.label())
        }).flatten();
        value["editor"] = json!({
            "game_attached": attached, "game_focus": me_ui_bridge::CanvasA11ySnapshot::owns_id(tree.focus),
            "shell_nodes": tree.nodes.iter().filter(|(id, _)| !me_ui_bridge::CanvasA11ySnapshot::owns_id(*id)).count(),
            "panel": format!("{:?}", self.state.focus_panel), "shell_focus": shell_focus,
            "game_captured": self.state.game_captured(),
        });
        if !self.shell_actions.is_empty() { value["editor"]["shell_actions"] = json!(std::mem::take(&mut self.shell_actions)); }
        if self.app.world.contains_resource::<CanvasA11yCallbackTrace>() {
            let viewport = canvas.frame().view().map(|view| {
                let slot = view.viewport.window_slot;
                json!({ "slot_px": [slot.x, slot.y, slot.width, slot.height], "target_size": view.viewport.target_size, "dpi": view.viewport.dpi_scale })
            });
            let diff = self.previous_tree.as_ref().map(|previous| tree_diff(previous, tree));
            let callbacks = self.app.world.resource_mut::<CanvasA11yCallbackTrace>().take();
            value["evidence"] = json!({ "tree_update": tree, "tree_diff": diff, "callbacks": callbacks,
                "viewport": viewport, "client_origin_px": self.client_origin, "scrollbar": ScrollbarReplayTrace::sample(&mut self.app.world) });
            if let Some(mut trace) = self.app.world.get_resource_mut::<GameWheelTrace>() && !trace.0.is_empty() {
                value["evidence"]["game_wheel"] = json!(std::mem::take(&mut trace.0));
            }
            self.previous_tree = Some(tree.clone());
        }
        Ok(value)
    }

    fn frame(&mut self, before_input: Vec<CanvasA11yReplayEvent>, frame: CanvasA11yReplayFrame) -> Result<(), String> {
        self.pads.begin_frame();
        let mut elapsed = 0.0;
        let focus_lost = frame.input.iter().any(|event| matches!(event, CanvasEvent::FocusLost));
        if focus_lost { self.set_foreground(false); }
        if !before_input.is_empty() {
            self.app.world.resource_scope(|world, mut canvas: me_ecs::Mut<CanvasRuntime>| {
                self.reader.replay(self.state, &mut canvas, world, &self.tree, self.foreground, &CanvasNavOutput::default(), &mut self.playback, before_input);
            });
        }
        for event in frame.input {
            match event {
                CanvasEvent::Resize(width, height) => { self.size = [width, height]; self.layout()?; }
                CanvasEvent::Dpi(dpi) => { self.set_dpi(dpi)?; self.layout()?; }
                _ if !self.foreground || !self.state.game_captured() => {}
                CanvasEvent::StepMs(ms) => elapsed += ms as f32 * 0.001,
                event => self.input(event),
            }
        }
        let pads = [(GamepadId(0), self.pads)];
        self.state.flush_game_input_frame_with(self.app, elapsed, &pads, None, |state, canvas, world, output| {
            self.reader.replay(state, canvas, world, &self.tree, self.foreground, output, &mut self.playback, frame.accessibility);
        });
        if self.state.game_live() { self.app.tick_fixed_once(); }
        Ok(())
    }

    fn input(&mut self, event: CanvasEvent) {
        match event {
            CanvasEvent::Pointer(action, position) => {
                let position = position.map(|[x, y]| [x + self.origin[0], y + self.origin[1]]);
                self.state.route_game_pointer(self.app, self.slot(), position, action);
            }
            CanvasEvent::Wheel { position, delta, shift } => {
                let position = [position[0] + self.origin[0], position[1] + self.origin[1]];
                let delta = match delta {
                    CanvasWheelDelta::Lines([x, y]) => winit::event::MouseScrollDelta::LineDelta(x, y),
                    CanvasWheelDelta::PhysicalPixels([x, y]) => winit::event::MouseScrollDelta::PixelDelta(winit::dpi::PhysicalPosition::new(x as f64, y as f64)),
                };
                let mut controls = EditorInputController::default();
                controls.cursor_px = position;
                if shift { controls.modifiers = winit::keyboard::ModifiersState::SHIFT; }
                controls.handle_wheel(delta, Some(&self.tree), self.state, self.app);
            }
            CanvasEvent::Key { key, phase, modifiers } => {
                let input = &mut self.state.game_input;
                input.platform.modifiers = modifiers;
                if matches!(phase, KeyPhase::Tap | KeyPhase::Down) && !input.platform.is_key_down(key) {
                    input.key_presses.push(key);
                    input.key_modifiers = Some(modifiers);
                    input.platform.set_key(key, true);
                }
                if matches!(phase, KeyPhase::Tap | KeyPhase::Up) { input.platform.set_key(key, false); }
            }
            CanvasEvent::Modifiers(modifiers) => self.state.game_input.platform.modifiers = modifiers,
            CanvasEvent::MouseButton(button, down) => self.state.game_input.platform.set_mouse_button(button, down),
            CanvasEvent::Text(text) => self.state.game_input.platform.typed_chars.push_str(&text),
            CanvasEvent::Ime(event) => self.state.game_input.replay_ime(event),
            CanvasEvent::GamepadButton(button, down) => {
                self.pads.connected = true;
                if down && !self.pads.pressed.contains(button) { self.pads.just_pressed.insert(button); self.pads.pressed.insert(button); }
                if !down && self.pads.pressed.contains(button) { self.pads.just_released.insert(button); self.pads.pressed.remove(button); }
            }
            CanvasEvent::GamepadStick(axes) => { self.pads.connected = true; self.pads.left_stick = me_base::Vec2::from_array(axes); }
            CanvasEvent::Touch(_) | CanvasEvent::Resize(..) | CanvasEvent::Dpi(_) | CanvasEvent::StepMs(_) | CanvasEvent::FocusLost | CanvasEvent::FocusGained => {}
        }
    }

    fn set_foreground(&mut self, foreground: bool) {
        self.foreground = foreground;
        self.state.game_window_focus(self.app, foreground);
        if !foreground { self.pads = GamepadState::default(); }
    }

    fn set_dpi(&mut self, dpi: f32) -> Result<(), String> {
        if !dpi.is_finite() || !(0.25..=8.0).contains(&dpi) { return Err("invalid Canvas replay DPI".into()); }
        self.dpi = dpi;
        Ok(())
    }

    fn selection(&self) -> Option<u64> {
        self.state.selected.and_then(|entity| me_scene::scene_record_id(&self.app.world, entity))
    }

    fn scene_click(&mut self, [x, y]: [f32; 2]) -> Result<(), String> {
        use winit::event::{ElementState, MouseButton};
        if !self.foreground || ![x, y].into_iter().all(|axis| (0.0..1.0).contains(&axis)) { return Err("SceneClick requires foreground and normalized Scene coordinates".into()); }
        let rect = crate::controls_ctx::find_named_rect(&self.tree, "scene_view").filter(|rect| rect.width > 0.0 && rect.height > 0.0).ok_or("Scene viewport unavailable")?;
        let position = [rect.x + rect.width * x, rect.y + rect.height * y];
        let before = self.selection();
        let mut controls = EditorInputController::default();
        controls.handle_cursor_moved(position[0], position[1], Some(&self.tree), self.state, self.app);
        for phase in [ElementState::Pressed, ElementState::Released] {
            controls.handle_mouse_button(MouseButton::Left, phase, &self.tree, self.state, self.app, None);
        }
        self.shell_actions.push(json!({ "kind": "scene_click", "position_px": position, "selection_before": before, "selection_after": self.selection() }));
        Ok(())
    }

    fn ctrl_key(&mut self, key: winit::keyboard::KeyCode) {
        let mut controls = EditorInputController::default();
        controls.modifiers = winit::keyboard::ModifiersState::CONTROL;
        for pressed in [true, false] {
            controls.route_key(crate::keyboard::EditorKeyInput { code: Some(key), pressed, repeat: false, text: None }, self.state, self.app, None);
        }
    }

    fn append_scene_name(&mut self, suffix: &str) -> Result<(), String> {
        use winit::keyboard::KeyCode;
        if !self.foreground || self.state.is_playing || self.state.focus_panel != FocusPanel::Scene || self.state.selected.is_none() {
            return Err("AppendSceneName requires a Scene selection in Edit Mode".into());
        }
        let mut controls = EditorInputController::default();
        for (code, text) in [(Some(KeyCode::F2), None), (None, Some(suffix)), (Some(KeyCode::Enter), None)] {
            controls.route_key(crate::keyboard::EditorKeyInput { code, pressed: true, repeat: false, text }, self.state, self.app, None);
            if code.is_some() { controls.route_key(crate::keyboard::EditorKeyInput { code, pressed: false, repeat: false, text: None }, self.state, self.app, None); }
        }
        Ok(())
    }

    fn ctrl_save(&mut self) -> Result<(), String> {
        if !self.foreground { return Err("CtrlSave requires foreground".into()); }
        let path = self.state.active_scene_path.clone().ok_or("CtrlSave requires an open scene")?;
        let hash = || std::fs::read(&path).map(|bytes| blake3::hash(&bytes).to_hex().to_string()).map_err(|error| format!("read {}: {error}", path.display()));
        let before = hash()?;
        let dirty_before = self.state.scene_dirty;
        self.ctrl_key(winit::keyboard::KeyCode::KeyS);
        self.shell_actions.push(json!({ "kind": "ctrl_save", "scene": self.state.rel_path(&path), "hash_before": before, "hash_after": hash()?,
            "dirty_before": dirty_before, "dirty_after": self.state.scene_dirty, "selection_after": self.selection() }));
        Ok(())
    }

    fn host_event(&mut self, event: HostEvent) -> Result<(), String> {
        use crate::tool_state::frame_debugger_actions::{Status, Target};
        match event {
            HostEvent::Play => self.start(),
            HostEvent::Stop => { self.state.exit_play_mode(self.app); }
            HostEvent::Pause(paused) => { if self.state.is_paused != paused { self.state.toggle_pause(); } }
            HostEvent::FrameDebugger(frozen) => {
                self.state.tools.frame_dbg.target = Target::Game;
                self.state.tools.frame_dbg.status = if frozen { Status::Frozen } else { Status::Disabled };
            }
            HostEvent::WindowFocus(foreground) => self.set_foreground(foreground),
            HostEvent::GameVisible(visible) => {
                if visible { self.state.open_dock_panel("game_view", "Game", &["scene_view"]); }
                else {
                    self.state.release_game_input();
                    self.state.focus_panel = FocusPanel::Scene;
                    self.state.dock.maximized = None;
                    self.state.dock.focus_or_open_tab(DockTab::new("scene_view", "Scene", false), &["game_view"]);
                }
            }
            HostEvent::Capture(captured) => {
                if captured && self.foreground && self.state.game_live() && self.state.dock.is_tab_active("game_view") {
                    self.state.focus_panel = FocusPanel::Game;
                    self.state.game_input.captured = true;
                } else {
                    self.state.release_game_input();
                    self.state.flush_game_pointer(self.app);
                }
            }
            HostEvent::CtrlPanel(digit) => {
                use winit::keyboard::KeyCode;
                let key = match digit {
                    1 => KeyCode::Digit1, 2 => KeyCode::Digit2, 3 => KeyCode::Digit3, 4 => KeyCode::Digit4, 5 => KeyCode::Digit5,
                    8 => KeyCode::Digit8, _ => return Err("expected a panel shortcut digit 1..5 or 8".into()),
                };
                self.ctrl_key(key);
            }
            HostEvent::SceneClick(position) => self.scene_click(position)?,
            HostEvent::AppendSceneName(suffix) => self.append_scene_name(&suffix)?,
            HostEvent::CtrlSave => self.ctrl_save()?,
            HostEvent::Modal(open) => self.state.active_modal = if open { ActiveModal::ProjectSettings } else { ActiveModal::None },
            HostEvent::SetViewport { size, dpi, content_origin_px, client_origin_px } => {
                if size.into_iter().any(|side| side > 16384) || !content_origin_px.into_iter().all(f32::is_finite) || !client_origin_px.into_iter().all(f64::is_finite) {
                    return Err("invalid Canvas screen reader viewport".into());
                }
                self.set_dpi(dpi)?;
                self.size = size;
                self.origin = content_origin_px;
                self.client_origin = client_origin_px;
            }
            HostEvent::RefreshViewport => self.reader.refresh(self.state, self.app, None, self.foreground),
            HostEvent::DestroyWindow => {
                self.state.exit_play_mode(self.app);
                self.set_foreground(false);
                self.reader.refresh(self.state, self.app, None, false);
            }
            HostEvent::OpenScene(path) => self.state.open_scene_document(&path, self.app)?,
            HostEvent::ScrollbarEdit(edit) => edit.apply(&mut self.app.world)?,
        }
        Ok(())
    }
}

fn place_game_viewport(tree: &mut UiTree, slot: UiRect) -> UiRect {
    let Some((anchor, measured)) = tree.iter().find_map(|(id, node)| {
        matches!(node.kind, WidgetKind::ViewportSlot { view_id: 2, .. }).then_some((id, node.computed_rect))
    }) else { return UiRect::default(); };
    if crate::game_input::physical_game_slot(measured).is_some() && crate::game_input::physical_game_slot(slot).is_some() {
        // Map the measured shell into the replay's client coordinates. Hit testing
        // must see the slot, its ancestor clips and any shell overlays in the same space.
        let x_scale = slot.width / measured.width;
        let y_scale = slot.height / measured.height;
        let rects: Vec<_> = tree.iter().map(|(id, node)| (id, node.computed_rect)).collect();
        for (id, rect) in rects {
            tree.get_mut(id).unwrap().computed_rect = UiRect {
                x: slot.x + (rect.x - measured.x) * x_scale,
                y: slot.y + (rect.y - measured.y) * y_scale,
                width: rect.width * x_scale,
                height: rect.height * y_scale,
            };
        }
    }
    tree.get_mut(anchor).unwrap().computed_rect = slot;
    slot
}

fn tree_diff(previous: &accesskit::TreeUpdate, current: &accesskit::TreeUpdate) -> Value {
    let before: HashMap<_, _> = previous.nodes.iter().map(|(id, node)| (*id, node)).collect();
    let after: HashSet<_> = current.nodes.iter().map(|(id, _)| *id).collect();
    let changed: Vec<_> = current.nodes.iter().filter(|(id, node)| before.get(id).copied() != Some(node)).collect();
    let removed: Vec<_> = previous.nodes.iter().filter_map(|(id, _)| (!after.contains(id)).then_some(id)).collect();
    json!({ "changed": changed, "removed": removed, "focus_before": previous.focus, "focus_after": current.focus })
}
