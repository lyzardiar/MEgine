use super::Options;
use me_scene::animation_2d::blend_tree_evidence::Replay;

pub(super) fn validate(options: &mut Options, has_frame_override: bool) -> Result<(), String> {
    if options.animator_blend_tree_1d_trace.is_none() { return Ok(()); }

    options.cooked_animator_override_layer &= options.scene.is_none();
    if options.cooked_animator_override_layer {
        if !options.nographics { return Err("cooked Animator override trace requires --nographics".into()); }
    } else {
        let scene = options.scene.as_deref().ok_or("--animator-blend-tree-1d-trace requires --scene FIXTURE")?;
        Replay::for_scene(scene)?;
    }
    if options.capture.is_some() || options.frame_debug_capture.is_some() || options.static_mesh_lod_plan.is_some()
        || options.audio_report.is_some() || options.cooked_physics_report_flag().is_some() || options.physics_3d_joints_replay.is_some()
        || options.localization_replay.is_some() || options.canvas_event_trigger_report.is_some()
        || options.animated_tiles_report.is_some() || options.screen_reader_replay.is_some() || options.camera_follow_report.is_some()
        || options.platformer_state_report.is_some() || options.particle_2d_collision_report.is_some() || options.particle_2d_subemitters_report.is_some()
        || has_frame_override || options.event_script.is_some() || !options.clicks.is_empty()
    {
        return Err("--animator-blend-tree-1d-trace requires its own fixed-step schedule and output directory".into());
    }
    Ok(())
}
