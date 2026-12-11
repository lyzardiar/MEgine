use crate::{canvas::PlayerCanvas, initialize_player_session, new_player_app};
use me_app::App;
use me_ecs::World;
use me_scene::SceneScriptHost;
use me_ui_bridge::canvas_layout_flush_replay as fixture;
use std::path::Path;

struct NativeReplay {
    app: App,
    canvas: Option<PlayerCanvas>,
}

impl fixture::Host for NativeReplay {
    fn world(&self) -> &World { &self.app.world }
    fn world_mut(&mut self) -> &mut World { &mut self.app.world }
    fn start(&mut self) {
        let [width, height] = fixture::SIZE;
        self.canvas = Some(PlayerCanvas::new(&mut self.app, width, height, 1.0, 4096).unwrap());
        let scripts = me_script::ScriptSessionOptions::player(".", None).with_adapter(SceneScriptHost);
        let scripts = fixture::script_options(&mut self.app.world, scripts);
        me_vfx::begin_particle_script_emit_session_2d(&mut self.app.world);
        initialize_player_session(&mut self.app, scripts).expect("start Canvas layout replay scripts");
    }
    fn prepare_view(&mut self, size: [u32; 2]) {
        self.canvas.as_mut().unwrap().prepare_replay_view(&mut self.app, size).unwrap();
    }
    fn frame(&mut self) { self.canvas.as_ref().unwrap().tick(&mut self.app, 1.0 / 60.0, |_| {}); }
}

pub(crate) fn run(path: &Path) -> Result<(), String> {
    fixture::write_report(path, "native-player", || NativeReplay { app: new_player_app(true), canvas: None }).map_err(|error| error.to_string())
}
