//! Editor Play session adapter for the shared input action router.

use crate::state::{EditorState, audio};
use me_app::App;
use me_ecs::World;
use me_platform::action_eval::ActionEvaluator;
use me_platform::action_model::{ActionBindings, InputActionAsset, INPUT_ACTIONS_PATH};
use me_platform::Modifiers;
use me_script::ScriptActionState;
use me_ui_bridge::canvas_replay::CanvasEvent;
use me_ui_bridge::input_actions::{CanvasActionFeedback, GameActionRuntime};
use std::{convert::Infallible, path::PathBuf, time::Instant};

#[derive(Default)]
pub(crate) struct GameActions {
    route: GameActionRuntime,
    start: Option<Instant>,
    frame: u64,
    frame_open: bool,
    pub(crate) pending_keys: Vec<CanvasEvent>,
    pub(crate) modifiers: Modifiers,
    pub(crate) override_path: Option<PathBuf>,
}

fn evaluator(world: &mut World) -> Option<&mut ActionEvaluator> {
    world.get_resource_mut::<ScriptActionState>().map(|state| state.into_inner().evaluator_mut())
}

impl GameActions {
    pub(crate) fn start(&mut self, app: &mut App, project: &std::path::Path) -> Result<(), String> {
        let path = project.join(INPUT_ACTIONS_PATH);
        let (bindings, error) = match ActionBindings::load(&path, self.override_path.as_deref()) {
            Ok(bindings) => (bindings, None),
            Err(error) => (ActionBindings::new(InputActionAsset::builtin_default()).expect("valid built-in input actions"), Some(error)),
        };
        app.world.insert_resource(ScriptActionState::new(ActionEvaluator::new(bindings), self.override_path.clone()));
        self.start = Some(Instant::now());
        error.map_or(Ok(()), |err| Err(format!("{}: {err}", path.display())))
    }

    pub(crate) fn stop(&mut self, app: &mut App) {
        app.world.remove_resource::<ScriptActionState>();
        *self = Self::default();
    }

    pub(crate) fn begin(&mut self, world: &mut World) {
        if let Some(start) = self.start.filter(|_| !self.frame_open) {
            self.frame_open = true;
            self.frame += 1;
            self.route.begin_frame(world, evaluator, self.frame, start.elapsed());
        }
    }

    pub(crate) fn finish(&mut self) { self.frame_open = false; }

    pub(crate) fn running(&self) -> bool { self.start.is_some() }

    pub(crate) fn listening(&self, world: &World) -> bool {
        world.get_resource::<ScriptActionState>().is_some_and(|state| state.evaluator().rebind_owns_input())
    }

    pub(crate) fn conflict_owns_escape(&self, world: &World) -> bool {
        world.get_resource::<ScriptActionState>().is_some_and(|state| state.evaluator().rebind_owns_escape())
    }

    pub(crate) fn set_enabled(&mut self, world: &mut World, enabled: bool) {
        self.begin(world);
        let was_active = self.route.is_active();
        self.route.set_enabled(world, evaluator, enabled, |_| {});
        if !was_active && self.route.is_active() {
            self.event(world, CanvasEvent::Modifiers(self.modifiers), false, |world, _| {
                CanvasActionFeedback::from_canvas(world.resource::<me_ui_bridge::CanvasRuntime>(), false, Default::default())
            });
        } else if !enabled {
            for event in std::mem::take(&mut self.pending_keys) {
                self.event(world, event, true, |_, _| Default::default());
            }
        }
    }

    pub(crate) fn event(&mut self, world: &mut World, event: CanvasEvent, reserved: bool,
        mut canvas: impl FnMut(&mut World, CanvasEvent) -> CanvasActionFeedback,
    ) {
        self.begin(world);
        let Ok::<(), Infallible>(()) = self.route.route_event(world, evaluator, event, reserved, |world, event| Ok(canvas(world, event)));
    }

    pub(crate) fn finish_keys(&mut self, world: &mut World, feedback: &CanvasActionFeedback) {
        self.route.sync_canvas(world, evaluator, feedback);
        for event in std::mem::take(&mut self.pending_keys) {
            self.event(world, event, false, |_, _| CanvasActionFeedback {
                pointer_consumed: false, text_editing: feedback.text_editing, nav: feedback.nav.clone(),
            });
        }
    }
}

pub(crate) fn flush_save(app: &mut App) -> Result<(), me_platform::action_model::ActionStorageError> {
    app.world.get_resource_mut::<ScriptActionState>().map_or(Ok(()), |mut state| state.flush_save())
}

impl EditorState {
    pub(crate) fn toggle_audio_pause(&mut self, app: &mut App) {
        self.toggle_pause();
        self.flush_game_pointer(app);
        if self.is_playing { audio::lifecycle(app, audio::Lifecycle::Pause(self.is_paused)); }
    }

    pub(crate) fn track_uncaptured_game_mouse(&mut self, app: &mut App, tree: &me_ui::UiTree, cursor: [f32; 2], button: winit::event::MouseButton, down: bool) {
        if !self.is_playing || self.game_captured() { return; }
        let Some(button) = crate::game_input::mouse_button(button) else { return };
        if down && button == me_platform::MouseButton::Left && self.game_live() && crate::game_input::game_view_hit(tree, cursor) { return; }
        self.sync_game_action_gate(app);
        self.game_input.actions.event(&mut app.world, CanvasEvent::MouseButton(button, down), true, |_, _| Default::default());
    }
}
