#[cfg(target_arch = "wasm32")]
#[path = "../src/particle_state_tests.rs"]
mod replay;

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = console, js_name = error)]
    fn report_panic(message: &str);
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn run_particle_state_replay() {
    std::panic::set_hook(Box::new(|panic| report_panic(&panic.to_string())));
    replay::run_wasm();
}

fn main() {}
