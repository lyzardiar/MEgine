//! Fixed-step Editor Game reports for existing projects and scenes.

use super::{Editor, Result, require, start_game};
use me_app::Time;
use me_gpu::{GpuDevice, GpuDeviceConfig};
use std::{fs, io::Write, path::Path};

const FLAG: &str = "--capture-game-frame-events";
const SIZE: [u32; 2] = [320, 180];
const FIXED_DT: f64 = 1.0 / 60.0;

pub(super) fn run_if_requested(args: &[String]) -> Option<Result> {
    let index = args.iter().position(|arg| arg == FLAG)?;
    Some((|| {
        require(args.iter().any(|arg| arg == "--nographics"), format!("{FLAG} requires --nographics"))?;
        let Some([project, scene, steps, output]) = args.get(index + 1..index + 5).filter(|values| values.iter().all(|arg| !arg.is_empty() && !arg.starts_with("--"))) else {
            return Err(format!("expected {FLAG} <project> <scene> <step[,step...]> <output directory>").into());
        };
        let mut steps = steps.split(',').map(str::parse::<u32>).collect::<std::result::Result<Vec<_>, _>>()
            .map_err(|error| format!("invalid fixed-step list: {error}"))?;
        steps.sort_unstable();
        steps.dedup();
        let project = fs::canonicalize(project)?;
        require(project.is_dir(), format!("project is not a directory: {}", project.display()))?;
        let scene_path = project.join(scene);
        require(scene_path.is_file(), format!("scene does not exist: {}", scene_path.display()))?;
        me_base::init_telemetry(false);
        let gpu = GpuDevice::new_headless(GpuDeviceConfig { disable_timestamp_query: true, ..Default::default() })?;
        let mut editor = Editor::new(gpu, project);
        editor.load(scene)?;
        editor.state.game_aspect = crate::state::GameAspect::Free;
        editor.app.world.resource_mut::<Time>().fixed_dt = FIXED_DT as f32;
        let (slot, _) = start_game(&mut editor, SIZE)?;
        let mut current = 0;
        for step in steps {
            for _ in current..step { editor.state.step_play_frame(&mut editor.app); }
            let time = editor.app.world.resource::<Time>();
            require(editor.state.is_playing && time.frame_count == u64::from(step) && time.fixed_step_seconds() == FIXED_DT,
                format!("expected Game Play F{step} at {FIXED_DT}s, got F{} at {}s", time.frame_count, time.fixed_step_seconds()))?;
            let capture = editor.compositor.freeze_game_capture(&mut editor.app, &mut editor.state, slot)?;
            let report = capture.report();
            require(report.target_size == SIZE, format!("Game F{step} resolved to {:?}, expected {SIZE:?}", report.target_size))?;
            let ron = ron::ser::to_string_pretty(report, ron::ser::PrettyConfig::default())?;
            let directory = Path::new(output).join(format!("F{step}"));
            fs::create_dir_all(&directory)?;
            let path = directory.join("report.ron");
            fs::File::create_new(&path).and_then(|mut file| file.write_all(ron.as_bytes())).map_err(|error| format!("write {}: {error}", path.display()))?;
            println!("Game F{step}: {} / {}, {} passes, {} events, {}", report.adapter_name, report.backend, report.passes.len(), report.events.len(), path.display());
            current = step;
        }
        Ok(())
    })())
}
