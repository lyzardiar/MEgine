use super::{WebCanvasView, configure_view, new_game_app, prepare_script_view, publish_canvas_layout, start_scripts};
use me_app::App;
use me_ecs::World;
use me_scene::SceneScriptHost;
use me_ui_bridge::{CanvasViewport, canvas_layout_flush_replay as fixture};
use wasm_bindgen::prelude::*;

const MAX_TEXTURE_SIDE: u32 = 4096;

struct WebReplay {
    app: App,
    view: WebCanvasView,
}

impl fixture::Host for WebReplay {
    fn world(&self) -> &World { &self.app.world }
    fn world_mut(&mut self) -> &mut World { &mut self.app.world }
    fn start(&mut self) {
        configure_view(&mut self.app, self.view.viewport.target_size, MAX_TEXTURE_SIDE);
        self.app.tick_edit_only();
        prepare_script_view(&mut self.app, self.view, MAX_TEXTURE_SIDE);
        let scripts = me_script::ScriptSessionOptions::player("", None).with_adapter(SceneScriptHost);
        let scripts = fixture::script_options(&mut self.app.world, scripts);
        start_scripts(&mut self.app, scripts).expect("start Canvas layout replay scripts");
    }
    fn prepare_view(&mut self, [width, height]: [u32; 2]) {
        self.view.viewport = CanvasViewport::from_target(width, height, 1.0);
        prepare_script_view(&mut self.app, self.view, MAX_TEXTURE_SIDE);
    }
    fn frame(&mut self) {
        configure_view(&mut self.app, self.view.viewport.target_size, MAX_TEXTURE_SIDE);
        self.app.tick(1.0 / 60.0);
        publish_canvas_layout(&mut self.app, self.view, MAX_TEXTURE_SIDE);
    }
}

#[wasm_bindgen]
pub fn replay_canvas_layout_flush() -> String {
    let [width, height] = fixture::SIZE;
    let mut rows = Vec::new();
    fixture::write_jsonl(&mut rows, "web-wasm", || WebReplay {
        app: new_game_app(),
        view: WebCanvasView { viewport: CanvasViewport::from_target(width, height, 1.0), safe_fractions: [0.0; 4] },
    }).unwrap();
    String::from_utf8(rows).unwrap()
}
