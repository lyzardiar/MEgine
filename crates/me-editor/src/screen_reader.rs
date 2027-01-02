//! Editor Game accessibility host. The shell and Game share one window tree.

mod shell;
mod host;
#[cfg(windows)]
pub(crate) mod windows;
#[cfg(any(test, feature = "qa-harness"))]
pub(crate) use shell::game_node;

use crate::{game_input::GameContentSlot, state::{ActiveModal, EditorState}};
use me_app::App;
use accesskit::{NodeId, Rect, TreeUpdate};
use me_ui::{UiNodeId, UiTree};
use me_ui_bridge::{CanvasA11y, CanvasA11yHostState, CanvasA11ySnapshot, CanvasCancelSource, CanvasNavOutput, CanvasRuntime, CanvasViewport};

#[cfg(windows)]
use me_ui_bridge::{CanvasA11yDispatch, CanvasA11yGate, CanvasA11yRequest};

const GAME_VIEW: u64 = 2;

fn game_anchor(state: &EditorState, canvas: &CanvasRuntime, world: &me_ecs::World, tree: &UiTree) -> Option<UiNodeId> {
    if !state.is_playing || !state.dock.is_tab_active("game_view") { return None; }
    let anchor = shell::game_node(tree)?;
    let slot = crate::game_input::physical_game_slot(tree.get(anchor)?.computed_rect)?;
    let view = canvas.frame().view()?;
    let live = world.get_resource::<GameContentSlot>()?.0?;
    (view.id == GAME_VIEW && view.viewport.is_valid() && view.viewport.window_slot == live && live == slot).then_some(anchor)
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Presentation {
    mode: CanvasA11yHostState,
    viewport: Option<CanvasViewport>,
}

fn presentation(state: &EditorState, canvas: &CanvasRuntime, world: &me_ecs::World, tree: Option<&UiTree>, foreground: bool, scope: Option<&host::Scope>) -> Presentation {
    use CanvasA11yHostState as Mode;
    let viewport = tree.and_then(|tree| game_anchor(state, canvas, world, tree)
        .filter(|&anchor| scope.is_none_or(|scope| scope.contains(tree, anchor))))
        .and_then(|_| canvas.frame().view().map(|view| view.viewport));
    let mode = if viewport.is_none() { Mode::Withdrawn }
        else if state.active_modal != ActiveModal::None || !state.game_live() { Mode::FROZEN }
        else if foreground && state.game_captured() && state.focused_input == crate::state::FocusedInput::None { Mode::OPERABLE }
        else { Mode::READABLE };
    Presentation { mode, viewport }
}

fn after_input(mut next: Presentation, output: &CanvasNavOutput) -> Presentation {
    if next.mode == CanvasA11yHostState::OPERABLE && (output.consumption.blocked || output.canvas_cancel == Some(CanvasCancelSource::Escape)) {
        next.mode = CanvasA11yHostState::READABLE;
    }
    next
}

#[cfg(windows)]
#[derive(Clone)]
pub(crate) struct Queued {
    epoch: u64,
    request: CanvasA11yRequest,
}

#[derive(Default)]
pub(crate) struct EditorScreenReader {
    canvas: CanvasA11y,
    presentation: Presentation,
    epoch: u64,
    shell: Option<TreeUpdate>,
    tree: Option<TreeUpdate>,
    host: host::Host,
    scope: Option<host::Scope>,
}

impl EditorScreenReader {
    pub(crate) fn invalidate(&mut self) { self.epoch += 1; }

    #[cfg(windows)]
    fn set_host(&mut self, host: host::Host) {
        if self.host != host {
            self.host = host;
            self.shell = None;
            self.tree = None;
            self.scope = None;
            self.invalidate();
        }
    }

    fn scope(&self, state: &EditorState, tree: &UiTree) -> Option<host::Scope> {
        host::Scope::for_tree(tree, state.native_docks.regions(), self.host)
    }

    #[cfg(windows)]
    pub(crate) fn host_changed(&self, state: &EditorState, app: &App, tree: Option<&UiTree>, foreground: bool) -> bool {
        let scope = tree.and_then(|tree| self.scope(state, tree));
        app.world.get_resource::<CanvasRuntime>().is_some_and(|runtime| self.presentation != presentation(state, runtime, &app.world, tree, foreground, scope.as_ref()))
    }

    fn sync(&mut self, runtime: &CanvasRuntime, world: &me_ecs::World, next: Presentation) -> &CanvasA11ySnapshot {
        if next != self.presentation { self.invalidate(); }
        // Recompute moved physical bounds and revoke grants from the previous geometry.
        let moved = next.viewport != self.presentation.viewport;
        let mode = if next.mode == CanvasA11yHostState::FROZEN && moved { CanvasA11yHostState::READABLE } else { next.mode };
        self.presentation = next;
        if moved && mode == CanvasA11yHostState::OPERABLE { self.canvas.sync(runtime, world, CanvasA11yHostState::READABLE); }
        self.canvas.sync(runtime, world, mode)
    }

    pub(crate) fn refresh(&mut self, state: &EditorState, app: &App, tree: Option<&UiTree>, foreground: bool) {
        if let Some(tree) = tree {
            self.shell = Some(shell::shell_update(tree, state, foreground));
            self.scope = self.scope(state, tree);
        }
        let mut composed = self.shell.clone();
        if let Some(runtime) = app.world.get_resource::<CanvasRuntime>() {
            let next = presentation(state, runtime, &app.world, tree, foreground, self.scope.as_ref());
            let anchor = tree.and_then(|tree| game_anchor(state, runtime, &app.world, tree));
            let snapshot = self.sync(runtime, &app.world, next);
            if let (Some(update), Some(anchor), Some(viewport)) = (&mut composed, anchor, next.viewport) {
                let anchor = NodeId(anchor.to_raw_u64());
                if let Some((_, node)) = update.nodes.iter_mut().find(|(id, _)| *id == anchor) {
                    let slot = viewport.window_slot;
                    let (x, y) = (f64::from(slot.x), f64::from(slot.y));
                    node.set_bounds(Rect::new(x, y, x + f64::from(slot.width), y + f64::from(slot.height)));
                }
                snapshot.attach_to(update, anchor);
            }
        }
        if let (Some(update), Some(scope)) = (&mut composed, &self.scope) { scope.apply(update); }
        self.tree = composed;
    }

    #[cfg(any(test, feature = "qa-harness"))]
    pub(crate) fn replay(&mut self, state: &EditorState, runtime: &mut CanvasRuntime, world: &mut me_ecs::World, tree: &UiTree,
        foreground: bool, output: &CanvasNavOutput, replay: &mut me_ui_bridge::canvas_replay::CanvasA11yReplay,
        events: Vec<me_ui_bridge::canvas_replay::CanvasA11yReplayEvent>,
    ) {
        let scope = self.scope(state, tree);
        let next = after_input(presentation(state, runtime, world, Some(tree), foreground, scope.as_ref()), output);
        self.sync(runtime, world, next);
        replay.apply(&mut self.canvas, runtime, world, next.mode, events);
    }

    pub(crate) fn tree(&self) -> Option<&TreeUpdate> { self.tree.as_ref() }

    #[cfg(any(test, feature = "qa-harness"))]
    pub(crate) fn snapshot(&self) -> &CanvasA11ySnapshot { self.canvas.snapshot() }

    #[cfg(windows)]
    pub(crate) fn gate(&self) -> Option<(u64, CanvasA11yGate)> {
        (self.presentation.mode == CanvasA11yHostState::OPERABLE).then(|| (self.epoch, self.canvas.gate()))
    }

    #[cfg(windows)]
    pub(crate) fn dispatch(&mut self, state: &EditorState, runtime: &mut CanvasRuntime, world: &mut me_ecs::World, tree: Option<&UiTree>,
        foreground: bool, output: &CanvasNavOutput, queued: Queued,
    ) -> CanvasA11yDispatch {
        let scope = tree.and_then(|tree| self.scope(state, tree));
        let next = after_input(presentation(state, runtime, world, tree, foreground, scope.as_ref()), output);
        self.sync(runtime, world, next);
        if next.mode != CanvasA11yHostState::OPERABLE { return CanvasA11yDispatch::Blocked; }
        if queued.epoch != self.epoch { return CanvasA11yDispatch::Stale; }
        self.canvas.dispatch(runtime, world, queued.request)
    }
}
