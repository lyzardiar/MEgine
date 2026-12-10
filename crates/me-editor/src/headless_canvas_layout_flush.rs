use crate::{build_editor_shell_app, game_input::{GameContentSlot, GameViewportMetrics, physical_game_slot, sync_game_view}, state::EditorState};
use me_app::App;
use me_ecs::World;
use me_ui::UiRect;
use me_ui_bridge::canvas_layout_flush_replay as fixture;
use std::path::Path;

struct EditorReplay {
    app: App,
    state: EditorState,
    slot: UiRect,
}

impl EditorReplay {
    fn new(project: &Path) -> Self {
        let mut app = build_editor_shell_app(true);
        app.world.resource_mut::<me_render::RenderPipelineAsset>().render_scale = 1.0;
        app.world.insert_resource(GameViewportMetrics { texture_limit: 4096, dpi_scale: 1.0 });
        let [width, height] = fixture::SIZE;
        let slot = UiRect { x: 0.0, y: 0.0, width: width as f32, height: height as f32 };
        app.world.insert_resource(GameContentSlot(Some(slot)));
        Self { app, state: EditorState::for_project(project.to_owned(), project.join("Assets")), slot }
    }
}

impl fixture::Host for EditorReplay {
    fn world(&self) -> &World { &self.app.world }
    fn world_mut(&mut self) -> &mut World { &mut self.app.world }
    fn start(&mut self) {
        self.state.enter_play_mode_with(&mut self.app, |_, app, scripts| {
            let scripts = fixture::script_options(&mut app.world, scripts);
            me_script::begin_play_session(&mut app.world, scripts).expect("start Canvas layout replay scripts");
            Ok(())
        });
        assert!(self.state.is_playing);
    }
    fn prepare_view(&mut self, [width, height]: [u32; 2]) {
        self.slot.width = width as f32;
        self.slot.height = height as f32;
        self.app.world.insert_resource(GameContentSlot(physical_game_slot(self.slot)));
        sync_game_view(&mut self.app, &self.state, self.slot);
    }
    fn frame(&mut self) {
        self.state.flush_game_step(&mut self.app, 1.0 / 60.0);
        self.app.tick(1.0 / 60.0);
        self.state.sync_game_slot(&mut self.app, self.slot);
    }
}

pub(crate) fn run(path: &Path) -> Result<(), String> {
    // Editor Play initializes the full editor shell within the replay stack.
    std::thread::scope(|scope| {
        let worker = std::thread::Builder::new().name("canvas-layout-flush-verification".into()).stack_size(8 * 1024 * 1024);
        let job = worker.spawn_scoped(scope, || {
            let project = path.with_extension("fixture-project");
            fixture::write_report(path, "editor-play", || EditorReplay::new(&project)).map_err(|error| error.to_string())
        }).map_err(|error| error.to_string())?;
        job.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    })
}
