use me_ui_bridge::CanvasRuntime;

#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn run_canvas_raycast_all() {
    me_ui_bridge::verify_canvas_raycast_all(1, |world, runtime: &mut CanvasRuntime, view| {
        runtime.layout_frame(world, view);
    }, |_world, _path, _behavior, _hash| {
        #[cfg(target_arch = "wasm32")]
        {
            let namespace = js_sys::eval(&format!("({{ default: {_behavior} }})")).unwrap();
            let mut modules = me_script::WebJsModules::default();
            modules.insert(_path, _hash, namespace).unwrap();
            _world.insert_non_send(modules);
        }
    });
}

fn main() {
    #[cfg(not(target_arch = "wasm32"))]
    {
        run_canvas_raycast_all();
        println!("QuickJS CRA-01..10 passed");
    }
}
