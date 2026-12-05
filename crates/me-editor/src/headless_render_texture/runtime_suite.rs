//! Dispatch the shared entry to the runtime workstream's individual offscreen probes.

use super::Result;
use std::path::Path;

const FIXTURES: &str = "assets/camera-render-texture";
const STATES: [&str; 9] = ["S1-A", "S1-B", "S1-Stop", "Sprite-Restore", "S2-1", "S2-2", "S2-3", "S2-4", "S2-5"];

pub(super) fn verify(output: &Path) -> Result {
    let source = std::env::current_dir()?.join(FIXTURES);
    if !source.join("pixel-probes.json").is_file() { return Err(format!("Missing probe fixture at {}", source.display()).into()); }
    let output = std::path::absolute(output)?.join("runtime");
    let project = output.join("project");
    crate::headless_canvas::copy_fixture(&source, &project.join(FIXTURES))?;
    let mut failures = Vec::new();
    for [w, h] in [[1280, 720], [1024, 768]] {
        for state in STATES {
            let case = format!("{state}-{w}x{h}");
            let evidence = output.join(&case);
            let args = ["--nographics".into(), "--verify-camera-render-texture-runtime".into(), project.to_string_lossy().into_owned(),
                state.into(), w.to_string(), h.to_string(), evidence.to_string_lossy().into_owned()];
            match crate::headless_frame_debugger::run_if_requested(&args) {
                Some(Ok(())) => {},
                Some(Err(error)) => failures.push(format!("{case}: {error}")),
                None => return Err("Runtime Render Texture probe is unavailable in this candidate".into()),
            }
        }
    }
    if failures.is_empty() { Ok(()) } else { Err(failures.join("\n").into()) }
}
