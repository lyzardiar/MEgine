//! Editor Game accessibility host. The shell and Game share one window tree.

mod shell;
#[cfg(windows)]
pub(crate) mod windows;
pub(crate) use shell::game_node;

use crate::{game_input::GameContentSlot, state::{ActiveModal, EditorState}};
use me_app::App;
use accesskit::{NodeId, TreeUpdate};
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

fn canvas_modal(canvas: &CanvasRuntime, world: &me_ecs::World) -> bool {
    if canvas.open_dropdown().is_some() { return true; }
    let frame = canvas.frame();
    frame.roots.iter().any(|root| {
        let panel = world.get::<me_script::ScriptCanvasState>(root.entity)
            .filter(|state| state.input_enabled).and_then(|state| state.modal);
        panel.is_some_and(|panel| frame.node(panel).is_some_and(|node| node.canvas == root.entity) && frame.clipped_screen_rect(panel).is_some())
    })
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Presentation {
    mode: CanvasA11yHostState,
    viewport: Option<CanvasViewport>,
}

fn presentation(state: &EditorState, canvas: &CanvasRuntime, world: &me_ecs::World, tree: Option<&UiTree>, foreground: bool) -> Presentation {
    use CanvasA11yHostState as Mode;
    let viewport = tree.and_then(|tree| game_anchor(state, canvas, world, tree))
        .and_then(|_| canvas.frame().view().map(|view| view.viewport));
    let mode = if viewport.is_none() { Mode::Withdrawn }
        else if state.active_modal != ActiveModal::None || !state.game_live() { Mode::FROZEN }
        else if foreground && state.game_captured() && state.focused_input == crate::state::FocusedInput::None && !canvas_modal(canvas, world) { Mode::OPERABLE }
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
}

impl EditorScreenReader {
    pub(crate) fn invalidate(&mut self) { self.epoch += 1; }

    #[cfg(windows)]
    pub(crate) fn host_changed(&self, state: &EditorState, app: &App, tree: Option<&UiTree>, foreground: bool) -> bool {
        app.world.get_resource::<CanvasRuntime>().is_some_and(|runtime| self.presentation != presentation(state, runtime, &app.world, tree, foreground))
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
        if let Some(tree) = tree { self.shell = Some(shell::shell_update(tree, state)); }
        let mut composed = self.shell.clone();
        if let Some(runtime) = app.world.get_resource::<CanvasRuntime>() {
            let next = presentation(state, runtime, &app.world, tree, foreground);
            let anchor = tree.and_then(|tree| game_anchor(state, runtime, &app.world, tree));
            let snapshot = self.sync(runtime, &app.world, next);
            if let Some(update) = &mut composed && let Some(anchor) = anchor {
                snapshot.attach_to(update, NodeId(anchor.to_raw_u64()));
            }
        }
        self.tree = composed;
    }

    pub(crate) fn replay(&mut self, state: &EditorState, runtime: &mut CanvasRuntime, world: &mut me_ecs::World, tree: &UiTree,
        foreground: bool, output: &CanvasNavOutput, replay: &mut me_ui_bridge::canvas_replay::CanvasA11yReplay,
        events: Vec<me_ui_bridge::canvas_replay::CanvasA11yReplayEvent>,
    ) {
        let next = after_input(presentation(state, runtime, world, Some(tree), foreground), output);
        self.sync(runtime, world, next);
        replay.apply(&mut self.canvas, runtime, world, next.mode, events);
    }

    pub(crate) fn tree(&self) -> Option<&TreeUpdate> { self.tree.as_ref() }

    pub(crate) fn snapshot(&self) -> &CanvasA11ySnapshot { self.canvas.snapshot() }

    #[cfg(windows)]
    pub(crate) fn gate(&self) -> Option<(u64, CanvasA11yGate)> {
        (self.presentation.mode == CanvasA11yHostState::OPERABLE).then(|| (self.epoch, self.canvas.gate()))
    }

    #[cfg(windows)]
    pub(crate) fn dispatch(&mut self, state: &EditorState, runtime: &mut CanvasRuntime, world: &mut me_ecs::World, tree: Option<&UiTree>,
        foreground: bool, output: &CanvasNavOutput, queued: Queued,
    ) -> CanvasA11yDispatch {
        let next = after_input(presentation(state, runtime, world, tree, foreground), output);
        self.sync(runtime, world, next);
        if next.mode != CanvasA11yHostState::OPERABLE { return CanvasA11yDispatch::Blocked; }
        if queued.epoch != self.epoch { return CanvasA11yDispatch::Stale; }
        self.canvas.dispatch(runtime, world, queued.request)
    }
}
