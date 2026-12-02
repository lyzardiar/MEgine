//! Windows UIA transport for the Player Canvas.

use std::sync::{Arc, Mutex};

use accesskit::{ActionHandler, ActionRequest, ActivationHandler, DeactivationHandler, Node, NodeId, Role, TreeId, TreeInfo, TreeUpdate};
use accesskit_winit::Adapter;
use me_app::App;
use me_ecs::World;
use me_ui_bridge::{CanvasA11y, CanvasA11yGate, CanvasA11yHostState, CanvasA11yRequest, CanvasRuntime};
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoopProxy};
use winit::window::Window;

use crate::{PlayerUserEvent, canvas::screen_reader_state};

const WINDOW_ROOT: NodeId = NodeId(0);

pub enum Event {
    Lifecycle,
    Request { generation: u64, request: CanvasA11yRequest },
}

#[derive(Default)]
struct Ingress {
    active: bool,
    generation: u64,
    gate: Option<CanvasA11yGate>,
    request_id: u64,
}

impl Ingress {
    fn invalidate(&mut self) {
        self.generation = self.generation.checked_add(1).expect("Player UIA generation exhausted");
        self.gate = None;
    }
}

#[derive(Clone)]
struct Callbacks {
    ingress: Arc<Mutex<Ingress>>,
    proxy: EventLoopProxy<PlayerUserEvent>,
}

impl Callbacks {
    fn send(&self, event: Event) { let _ = self.proxy.send_event(PlayerUserEvent::ScreenReader(event)); }
}

impl ActivationHandler for Callbacks {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        {
            let mut ingress = self.ingress.lock().unwrap();
            ingress.invalidate();
            ingress.active = true;
        }
        self.send(Event::Lifecycle);
        None
    }
}

impl ActionHandler for Callbacks {
    fn do_action(&mut self, action: ActionRequest) {
        let queued = {
            let mut ingress = self.ingress.lock().unwrap();
            if !ingress.active { return; }
            ingress.request_id = ingress.request_id.checked_add(1).expect("Player UIA request ID exhausted");
            let Some(gate) = &ingress.gate else { return; };
            let Ok(request) = gate.prepare(ingress.request_id, action) else { return; };
            Event::Request { generation: ingress.generation, request }
        };
        self.send(queued);
    }
}

impl DeactivationHandler for Callbacks {
    fn deactivate_accessibility(&mut self) {
        {
            let mut ingress = self.ingress.lock().unwrap();
            ingress.active = false;
            ingress.invalidate();
        }
        self.send(Event::Lifecycle);
    }
}

fn window_tree() -> TreeUpdate {
    let mut root = Node::new(Role::Window);
    root.set_label("MEngine v2 Player");
    TreeUpdate { nodes: vec![(WINDOW_ROOT, root)], tree: Some(TreeInfo::new(WINDOW_ROOT)), tree_id: TreeId::ROOT, focus: WINDOW_ROOT }
}

pub struct WindowScreenReader {
    adapter: Adapter,
    ingress: Arc<Mutex<Ingress>>,
    canvas_a11y: CanvasA11y,
    pending: Vec<(u64, CanvasA11yRequest)>,
    last_tree: Option<TreeUpdate>,
    occluded: bool,
    focused: Option<bool>,
}

impl WindowScreenReader {
    pub fn new(event_loop: &ActiveEventLoop, window: &Window, proxy: EventLoopProxy<PlayerUserEvent>) -> Self {
        let ingress = Arc::new(Mutex::new(Ingress::default()));
        let callbacks = Callbacks { ingress: ingress.clone(), proxy };
        let adapter = Adapter::with_direct_handlers(event_loop, window, callbacks.clone(), callbacks.clone(), callbacks);
        Self { adapter, ingress, canvas_a11y: CanvasA11y::default(), pending: Vec::new(), last_tree: None, occluded: false, focused: None }
    }

    pub fn process_event(&mut self, window: &Window, event: &WindowEvent) {
        self.adapter.process_event(window, event);
        match event {
            WindowEvent::Occluded(occluded) => {
                self.occluded = *occluded;
                if *occluded { self.suspend_view(); }
            }
            WindowEvent::Resized(size) if size.width == 0 || size.height == 0 => self.suspend_view(),
            WindowEvent::Focused(focused) => {
                self.focused = Some(*focused);
                if !focused { self.invalidate_requests(); }
            }
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => self.invalidate_requests(),
            WindowEvent::CloseRequested => self.withdraw(),
            WindowEvent::Destroyed => self.invalidate_requests(),
            _ => {}
        }
    }

    pub fn queue(&mut self, event: Event) {
        match event {
            Event::Request { generation, request } => {
                let ingress = self.ingress.lock().unwrap();
                if ingress.active && ingress.generation == generation { self.pending.push((generation, request)); }
            }
            Event::Lifecycle => {
                let ingress = self.ingress.lock().unwrap();
                self.pending.retain(|(generation, _)| ingress.active && *generation == ingress.generation);
                self.last_tree = None;
            }
        }
    }

    fn invalidate_requests(&mut self) {
        self.ingress.lock().unwrap().invalidate();
        self.pending.clear();
    }

    pub fn suspend_view(&mut self) {
        self.invalidate_requests();
        self.canvas_a11y = CanvasA11y::default();
        self.update_adapter(window_tree());
    }

    pub fn withdraw(&mut self) {
        self.suspend_view();
        self.ingress.lock().unwrap().active = false;
    }

    fn update_adapter(&mut self, tree: TreeUpdate) {
        if self.last_tree.as_ref() == Some(&tree) { return; }
        self.last_tree = Some(tree.clone());
        self.adapter.update_if_active(|| tree);
    }

    fn host_state(&self, window: &Window, runtime: &CanvasRuntime) -> CanvasA11yHostState {
        screen_reader_state(runtime, !self.occluded && window.is_minimized() != Some(true), self.focused != Some(false) && window.has_focus())
    }

    pub fn publish(&mut self, window: &Window, app: &App) {
        if !self.ingress.lock().unwrap().active {
            self.canvas_a11y = CanvasA11y::default();
            return;
        }
        let runtime = app.world.resource::<CanvasRuntime>();
        let state = self.host_state(window, runtime);
        let mut tree = window_tree();
        let snapshot = self.canvas_a11y.sync(runtime, &app.world, state);
        snapshot.attach_to(&mut tree, WINDOW_ROOT);
        {
            let mut ingress = self.ingress.lock().unwrap();
            if !ingress.active { return; }
            ingress.gate = (state == CanvasA11yHostState::OPERABLE).then(|| self.canvas_a11y.gate());
        }
        self.update_adapter(tree);
    }

    pub fn dispatch_pending(&mut self, window: &Window, runtime: &mut CanvasRuntime, world: &mut World) {
        for (generation, request) in std::mem::take(&mut self.pending) {
            let state = self.host_state(window, runtime);
            {
                let ingress = self.ingress.lock().unwrap();
                if !ingress.active || ingress.generation != generation || state != CanvasA11yHostState::OPERABLE { continue; }
            }
            self.canvas_a11y.sync(runtime, world, state);
            self.canvas_a11y.dispatch(runtime, world, request);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use accesskit::{Action, Rect};
    use me_ui_bridge::CanvasA11ySnapshot;

    #[test]
    fn screen_reader_window_tree_preserves_client_physical_bounds() {
        let id = NodeId(1 << 63);
        let bounds = Rect::new(120.0, 108.0, 270.0, 156.0);
        let mut button = Node::new(Role::Button);
        button.set_bounds(bounds);
        button.add_action(Action::Click);
        let snapshot = CanvasA11ySnapshot { revision: 1, nodes: vec![(id, button)], focus: Some(id) };
        let mut tree = window_tree();
        assert!(snapshot.attach_to(&mut tree, WINDOW_ROOT));
        assert_eq!(tree.nodes[0].1.children(), &[id]);
        assert_eq!(tree.nodes[1].1.bounds(), Some(bounds));
        assert_eq!(tree.focus, id);
        assert!(CanvasA11ySnapshot::default().attach_to(&mut tree, WINDOW_ROOT));
        assert!(tree.nodes[0].1.children().is_empty());
        assert_eq!(tree.focus, WINDOW_ROOT);
    }
}
