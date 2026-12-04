//! Run fixture replays through the native Player offscreen session.

use super::begin_offscreen_session_with;
use crate::{args::Options, end_player_session, load_app};
use me_app::App;
use me_gpu::{GpuDevice, GpuDeviceConfig};
use me_scene::animation_2d::blend_tree_evidence::Replay;
use std::path::Path;

pub(super) fn run(app: &mut App, project: &Path, scene: &Path, script_entry: Option<String>, options: &Options, output: &Path) -> Result<(), String> {
    let replays = Replay::for_scene(scene)?;
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).map_err(|error| format!("initialize headless GPU: {error}"))?;
    for (index, &replay) in replays.iter().enumerate() {
        if index != 0 {
            let fresh = load_app(project, Some(scene), true)?;
            end_player_session(app);
            *app = fresh;
        }
        let mut initial = None;
        let (canvas, mut presentation) = begin_offscreen_session_with(app, project, None, script_entry.clone(), options, &gpu, (None, |app| {
            initial = Some(replay.initialize(app)?);
            Ok(())
        }))?;
        let initial = initial.ok_or("Player did not initialize the Animator fixture before F0")?;
        replay.record(app, initial, output, |app| {
            let stepped = canvas.tick_fixed_preparing_canvas(app, |app| { presentation.sync_canvas_mask_assets(app); });
            stepped.then_some(()).ok_or_else(|| "Player Canvas viewport could not advance a fixed step".into())
        })?;
    }
    Ok(())
}
