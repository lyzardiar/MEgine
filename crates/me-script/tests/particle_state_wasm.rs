#[cfg(target_arch = "wasm32")]
#[path = "../src/particle_state_tests.rs"]
mod replay;

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn run_particle_state_replay() { replay::run_wasm(); }

fn main() {}
