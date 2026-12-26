//! Official Windows AccessKit adapter. Provider threads only validate and enqueue.

use accesskit::{ActionHandler, ActionRequest, ActivationHandler, DeactivationHandler, TreeUpdate};
use accesskit_winit::Adapter;
use std::time::{Duration, Instant};
use me_app::App;
use me_ui::UiTree;
use me_ui_bridge::{CanvasA11yGate, CanvasNavOutput, CanvasRuntime};
use parking_lot::Mutex;
use std::{collections::VecDeque, sync::Arc};
use winit::{event::WindowEvent, event_loop::{ActiveEventLoop, EventLoopProxy}, window::{Window, WindowId}};

use crate::{EditorState, EditorUserEvent, NativeEditorRunner};
use super::{EditorScreenReader, Queued, host::Host};

pub(crate) enum Event {
    Lifecycle(WindowId),
    Request(WindowId, u64, Queued),
}

impl NativeEditorRunner {
    pub(crate) fn handle_screen_reader_event(&mut self, event: Event) {
        let Some(window) = &self.window else { return; };
        let id = match &event { Event::Lifecycle(id) | Event::Request(id, ..) => *id };
        let Some(reader) = (if id == window.id() { self.screen_reader.as_mut() } else {
            self.docks.by_id(id).and_then(|wid| self.docks.windows.get_mut(&wid)).map(|h| &mut h.reader)
        }) else { return };
        match event {
            Event::Lifecycle(_) => reader.lifecycle(),
            Event::Request(_, activation, request) => reader.queue(activation, request),
        }
        self.idle_settle_frames = 4;
        window.request_redraw();
    }
}

#[derive(Default)]
struct Ingress {
    active: bool,
    gate: Option<(u64, CanvasA11yGate)>,
    request_id: u64,
    activation: u64,
}

#[derive(Clone)]
struct Callbacks {
    window: WindowId,
    ingress: Arc<Mutex<Ingress>>,
    proxy: EventLoopProxy<EditorUserEvent>,
}

impl Callbacks {
    fn send(&self, event: Event) { let _ = self.proxy.send_event(EditorUserEvent::ScreenReader(event)); }

    fn activate(&self, active: bool) {
        {
            let mut ingress = self.ingress.lock();
            ingress.active = active;
            ingress.activation += 1;
            ingress.gate = None;
        }
        self.send(Event::Lifecycle(self.window));
    }
}

impl ActivationHandler for Callbacks {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        self.activate(true);
        None
    }
}

impl DeactivationHandler for Callbacks {
    fn deactivate_accessibility(&mut self) { self.activate(false); }
}

impl ActionHandler for Callbacks {
    fn do_action(&mut self, action: ActionRequest) {
        let (activation, queued) = {
            let mut ingress = self.ingress.lock();
            if !ingress.active { return; }
            let Some(id) = ingress.request_id.checked_add(1) else { return; };
            let Some((epoch, gate)) = ingress.gate.as_ref() else { return; };
            let Ok(request) = gate.prepare(id, action) else { return; };
            let queued = Queued { epoch: *epoch, request };
            ingress.request_id = id;
            (ingress.activation, queued)
        };
        self.send(Event::Request(self.window, activation, queued));
    }
}

pub(crate) struct WindowScreenReader {
    adapter: Adapter,
    ingress: Arc<Mutex<Ingress>>,
    reader: EditorScreenReader,
    pending: VecDeque<(u64, Queued)>,
    last_tree: Option<TreeUpdate>,
    occluded: bool,
}

impl WindowScreenReader {
    pub(crate) fn new(event_loop: &ActiveEventLoop, window: &Window, proxy: EventLoopProxy<EditorUserEvent>) -> Self {
        let ingress = Arc::new(Mutex::new(Ingress::default()));
        let callbacks = Callbacks { window: window.id(), ingress: Arc::clone(&ingress), proxy };
        let adapter = Adapter::with_direct_handlers(event_loop, window, callbacks.clone(), callbacks.clone(), callbacks);
        let mut reader = EditorScreenReader::default();
        reader.set_host(Host::Main);
        Self { adapter, ingress, reader, pending: VecDeque::new(), last_tree: None, occluded: false }
    }

    pub(crate) fn set_native_dock(&mut self, wid: u64) {
        self.reader.set_host(Host::Native(wid));
        self.lifecycle();
    }

    fn foreground(&self, window: &Window) -> bool {
        !self.occluded && window.has_focus() && window.is_minimized() != Some(true)
    }

    pub(crate) fn process_event(&mut self, window: &Window, event: &WindowEvent) {
        self.adapter.process_event(window, event);
        match event {
            WindowEvent::Occluded(occluded) => {
                self.occluded = *occluded;
                if *occluded { self.invalidate(); }
            }
            WindowEvent::Focused(false) | WindowEvent::ScaleFactorChanged { .. } | WindowEvent::Resized(_)
                | WindowEvent::CloseRequested | WindowEvent::Destroyed => self.invalidate(),
            _ => {}
        }
    }

    pub(crate) fn invalidate(&mut self) {
        self.ingress.lock().gate = None;
        self.reader.invalidate();
        self.pending.clear();
    }

    pub(crate) fn lifecycle(&mut self) {
        self.invalidate();
        self.last_tree = None;
    }

    pub(crate) fn publish(&mut self, window: &Window, state: &EditorState, app: &App, tree: Option<&UiTree>) {
        let activation = {
            let ingress = self.ingress.lock();
            if !ingress.active { return; }
            ingress.activation
        };
        let foreground = self.foreground(window);
        self.reader.refresh(state, app, tree, foreground);
        let Some(tree) = self.reader.tree().cloned() else { return; };
        {
            let mut ingress = self.ingress.lock();
            if !ingress.active || ingress.activation != activation { return; }
            ingress.gate = self.reader.gate();
        }
        if self.last_tree.as_ref() == Some(&tree) { return; }
        self.last_tree = Some(tree.clone());
        self.adapter.update_if_active(|| tree);
    }

    pub(crate) fn refresh_gate(&mut self, window: &Window, state: &EditorState, app: &App, tree: Option<&UiTree>) -> Option<Duration> {
        let started = tracing::enabled!(target: "me_editor::slow_frame", tracing::Level::DEBUG).then(Instant::now);
        if !self.ingress.lock().active { return started.map(|start| start.elapsed()); }
        if self.reader.host_changed(state, app, tree, self.foreground(window)) {
            self.publish(window, state, app, tree);
        }
        started.map(|start| start.elapsed())
    }

    pub(crate) fn queue(&mut self, activation: u64, queued: Queued) {
        let ingress = self.ingress.lock();
        if ingress.active && ingress.activation == activation { self.pending.push_back((activation, queued)); }
    }

    pub(crate) fn has_pending(&self) -> bool { !self.pending.is_empty() }

    pub(crate) fn drain(&mut self, window: &Window, state: &EditorState, runtime: &mut CanvasRuntime, world: &mut me_ecs::World,
        tree: Option<&UiTree>, output: &CanvasNavOutput,
    ) {
        while let Some((activation, queued)) = self.pending.pop_front() {
            let valid = {
                let ingress = self.ingress.lock();
                ingress.active && ingress.activation == activation
            };
            if valid {
                let _ = self.reader.dispatch(state, runtime, world, tree, self.foreground(window), output, queued);
            }
        }
    }
}
