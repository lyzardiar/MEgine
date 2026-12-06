use std::{ffi::OsString, path::Path};

use me_ui_bridge::line_renderer_2d_evidence::{self as evidence, Capture, GpuDeviceHandle, Input, SIZE};

pub(crate) fn run_if_requested(args: &[OsString]) -> Option<Result<(), String>> {
    evidence::run_if_requested(args, "player", capture, None)
}

fn capture(gpu: &GpuDeviceHandle, project: &Path, input: Input<'_>) -> Result<Capture, String> {
    let mut app = match input {
        Input::Scene(scene) | Input::BeforeSave(scene) => {
            let mut app = crate::new_player_app(true);
            me_scene::format::try_restore_scene_snapshot(&mut app.world, scene).map_err(|error| error.to_string())?;
            app
        }
        Input::Document(path) => {
            let path = path.canonicalize().map_err(|error| error.to_string())?;
            crate::load_app(project, Some(&path), true)?
        }
    };
    evidence::configure_pipeline(&mut app.world);
    let [width, height] = SIZE;
    let canvas = crate::canvas::PlayerCanvas::new(&mut app, width, height, 1.0, gpu.device.limits().max_texture_dimension_2d)?;
    crate::begin_player_session(&mut app, project, None)?;
    let result = (|| {
        let mut presentation = crate::presentation::Presentation::new(&mut app, gpu.clone(), crate::presentation::HEADLESS_FORMAT, project, None)?;
        me_scene::camera_follow_2d::begin_play_camera_follow_2d(&mut app.world);
        canvas.refresh(&mut app);
        let (rgba, _) = presentation.capture(&mut app, gpu, width, height)?;
        let frame = presentation.freeze_frame(&mut app, gpu, SIZE)?;
        Ok(Capture::new(rgba, frame.report().clone(), &mut app.world, input))
    })();
    crate::end_player_session(&mut app);
    result
}
