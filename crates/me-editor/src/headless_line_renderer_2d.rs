use std::{ffi::OsString, path::{Path, PathBuf}};

use me_gpu::wgpu;
use me_ui::UiRect;
use me_ui_bridge::line_renderer_2d_evidence::{self as evidence, Capture, GpuDeviceHandle, Input, SIZE};

const SLOT: UiRect = UiRect { x: 0.0, y: 0.0, width: SIZE[0] as f32, height: SIZE[1] as f32 };

const REOPEN: &str = "--line-renderer-2d-reopen-worker";

pub(crate) fn run_if_requested(args: &[OsString]) -> Option<Result<(), String>> {
    if let Some(index) = args.iter().position(|arg| arg == REOPEN) {
        return Some((|| {
            if !args.iter().any(|arg| arg == "--nographics") { return Err(format!("{REOPEN} requires --nographics")); }
            let paths = args.get(index + 1..index + 4).ok_or("missing reopen worker paths")?;
            let project = Path::new(&paths[0]);
            let document = Path::new(&paths[1]);
            let receipt = Path::new(&paths[2]);
            let gpu = me_gpu::GpuDevice::new_headless(me_gpu::GpuDeviceConfig { disable_timestamp_query: true, ..Default::default() }).map_err(display)?;
            let frame = capture_local(&gpu, project, Input::Document(document))?;
            std::fs::write(receipt, serde_json::to_vec(&frame).map_err(display)?).map_err(display)
        })());
    }
    evidence::run_if_requested(args, "editor", capture, Some(crate::inspector_panel::line_renderer_2d::run_line_renderer_2d_authoring))
}

fn display(error: impl std::fmt::Display) -> String { error.to_string() }

fn capture(gpu: &GpuDeviceHandle, project: &Path, input: Input<'_>) -> Result<Capture, String> {
    if let Input::Document(path) = input && path.file_name().is_some_and(|name| name == "line.mscene.ron") {
        return reopen(project, path);
    }
    capture_local(gpu, project, input)
}

fn reopen(project: &Path, document: &Path) -> Result<Capture, String> {
    let receipt: PathBuf = document.with_file_name("editor-reopen-worker.json");
    let run = std::process::Command::new(std::env::current_exe().map_err(display)?)
        .args(["--nographics", REOPEN]).arg(project).arg(document).arg(&receipt).output().map_err(display)?;
    if !run.status.success() {
        let stderr = String::from_utf8_lossy(&run.stderr);
        let last = stderr.lines().last().unwrap_or("no diagnostic");
        return Err(format!("fresh Editor reopen worker exited {}: {last}", run.status));
    }
    let result = std::fs::read(&receipt).map_err(display).and_then(|bytes| serde_json::from_slice(&bytes).map_err(display));
    if result.is_ok() { std::fs::remove_file(&receipt).map_err(display)?; }
    result
}

fn capture_local(gpu: &GpuDeviceHandle, project: &Path, input: Input<'_>) -> Result<Capture, String> {
    let mut app = crate::build_editor_app(true);
    app.insert_resource(crate::game_input::GameViewportMetrics { texture_limit: gpu.device.limits().max_texture_dimension_2d, dpi_scale: 1.0 });
    let mut state = crate::state::EditorState::for_project(project.to_owned(), project.join("assets"));
    state.game_maximize_on_play = false;
    state.game_show_gizmos = false;
    match input {
        Input::Scene(scene) | Input::BeforeSave(scene) => { me_scene::format::try_restore_scene_snapshot(&mut app.world, scene).map_err(|error| error.to_string())?; }
        Input::Document(path) => {
            let path = path.canonicalize().map_err(|error| error.to_string())?;
            state.open_scene_document(&path, &mut app)?;
        }
    }
    evidence::configure_pipeline(&mut app.world);
    state.enter_play_mode(&mut app);
    if !state.game_live() { return Err("Editor Game could not enter Play".into()); }
    let result = (|| {
        app.tick_edit_only();
        state.sync_game_slot(&mut app, SLOT);
        let mut compositor = crate::compositor::EditorCompositor::new(gpu.clone(), wgpu::TextureFormat::Rgba8UnormSrgb);
        let rgba = compositor.capture_game(&mut app, &mut state, SLOT).map_err(|error| error.to_string())?;
        if rgba.dimensions() != (SIZE[0], SIZE[1]) { return Err("unexpected Editor Game image size".into()); }
        let frame = compositor.freeze_game_capture(&mut app, &mut state, SLOT)?;
        Ok(Capture::new(rgba.into_raw(), frame.report().clone(), &mut app.world, input))
    })();
    state.exit_play_mode(&mut app);
    result
}
