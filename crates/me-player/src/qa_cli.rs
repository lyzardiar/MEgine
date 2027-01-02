//! QA CLI dispatchers and PNG output helpers (`--features qa-harness` or tests).

use crate::{
    area_force_2d_replay, box_cast_2d_replay, buoyancy_effector_2d_replay, canvas,
    capsule_cast_2d_replay, collider_distance_2d_replay, composite_collider_replay,
    constant_force_2d_replay, edge_collider_replay, headless_canvas_alpha_hit,
    headless_canvas_pixel_snap, headless_inline_sprites, line_renderer_2d_evidence,
    overlap_point_2d_replay, particle_limit_velocity_replay, particle_noise_replay,
    particle_script_emit_replay, physics_3d_capture, physics_read_2d_replay,
    polygon_collider_replay, relative_joint_2d_replay, scene_switch, script_execution_priority,
    sprite_mask_evidence, sprite_swap_replay, surface_effector_2d_replay, trail_evidence,
    virtual_camera_2d_replay,
};
use me_project::ProjectError;
use std::path::Path;

pub(crate) fn create_output_parent(path: &Path) -> Result<(), String> {
    if let Some(parent) = path.parent().filter(|parent| !parent.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|err| format!("create {}: {err}", parent.display()))?;
    }
    Ok(())
}

pub(crate) fn write_png(path: &Path, rgba: &[u8], width: u32, height: u32) -> Result<(), String> {
    use image::{
        ExtendedColorType, ImageEncoder,
        codecs::png::{CompressionType, FilterType, PngEncoder},
    };
    create_output_parent(path)?;
    let file = std::fs::File::create(path).map_err(|err| format!("save {}: {err}", path.display()))?;
    let writer = std::io::BufWriter::new(file);
    PngEncoder::new_with_quality(writer, CompressionType::Fast, FilterType::NoFilter)
        .write_image(rgba, width, height, ExtendedColorType::Rgba8)
        .map_err(|err| format!("save {}: {err}", path.display()))
}

pub(crate) fn dispatch_qa_cli(args: &[std::ffi::OsString]) -> Option<me_project::Result<()>> {
    if let Some(index) = args.iter().position(|arg| arg == "--verify-canvas-multi-touch") {
        let Some([fixture, report]) = args
            .get(index + 1..index + 3)
            .filter(|args| !args.iter().any(|arg| arg.to_string_lossy().starts_with("--")))
        else {
            return Some(Err(ProjectError::new(
                "InvalidArgument",
                "expected --verify-canvas-multi-touch <fixture.json> <report-dir>",
            )));
        };
        return Some(
            me_ui_bridge::canvas_multi_touch_replay::write_canvas_multi_touch_report(
                Path::new(fixture),
                Path::new(report),
            )
            .map_err(|error| ProjectError::new("CanvasMultiTouchVerificationFailed", error)),
        );
    }
    macro_rules! dispatch {
        ($code:literal, $expr:expr) => {
            if let Some(result) = $expr {
                return Some(result.map_err(|error| ProjectError::new($code, error.to_string())));
            }
        };
    }
    dispatch!("PhysicsReadReplayFailed", physics_read_2d_replay::run_if_requested(args));
    dispatch!("ParticleScriptEmit2DVerificationFailed", particle_script_emit_replay::run_if_requested(args));
    dispatch!("AdditiveSceneVerificationFailed", scene_switch::additive_verification::run_if_requested(args));
    dispatch!("ProjectSceneListVerificationFailed", scene_switch::run_if_requested(args));
    dispatch!("VirtualCamera2DVerificationFailed", virtual_camera_2d_replay::run_if_requested(args));
    dispatch!("SpritePartReplayFailed", sprite_swap_replay::run_if_requested(args));
    dispatch!("LineRenderer2DVerificationFailed", line_renderer_2d_evidence::run_if_requested(args));
    dispatch!("TrailRenderer2DVerificationFailed", trail_evidence::run_if_requested(args));
    if args.iter().any(|arg| arg == "--verify-canvas-raycast-all") {
        me_ui_bridge::verify_canvas_raycast_all(1, canvas::layout_canvas, |_, _, _, _| {});
        println!("Native Player CRA-01..10 passed");
        return Some(Ok(()));
    }
    dispatch!("CanvasPixelSnapVerificationFailed", headless_canvas_pixel_snap::run_if_requested(args));
    dispatch!("CanvasImageAlphaVerificationFailed", headless_canvas_alpha_hit::run_if_requested(args));
    dispatch!("ScriptExecutionPriorityVerificationFailed", script_execution_priority::run_if_requested(args));
    dispatch!("CanvasInlineSpriteVerificationFailed", headless_inline_sprites::run_if_requested(args));
    if let Some(index) = args.iter().position(|arg| arg == "--verify-canvas-text-links") {
        let output = args.get(index + 1).filter(|output| !output.to_string_lossy().starts_with("--"));
        if !args.iter().any(|arg| arg == "--nographics") || output.is_none() {
            return Some(Err(ProjectError::new(
                "InvalidArgument",
                "--verify-canvas-text-links requires --nographics and an output path",
            )));
        }
        return Some(
            me_ui_bridge::verify_canvas_text_links(Path::new(output.unwrap()))
                .map_err(|error| ProjectError::new("CanvasTextLinkVerificationFailed", error)),
        );
    }
    dispatch!("Physics3DVerificationFailed", physics_3d_capture::run_if_requested(args));
    dispatch!("CompositeColliderVerificationFailed", composite_collider_replay::run_if_requested(args));
    dispatch!("AreaForce2DVerificationFailed", area_force_2d_replay::run_if_requested(args));
    dispatch!("BuoyancyEffector2DVerificationFailed", buoyancy_effector_2d_replay::run_if_requested(args));
    dispatch!("RelativeJoint2DVerificationFailed", relative_joint_2d_replay::run_if_requested(args));
    dispatch!("SurfaceEffector2DVerificationFailed", surface_effector_2d_replay::run_if_requested(args));
    dispatch!("ConstantForce2DVerificationFailed", constant_force_2d_replay::run_if_requested(args));
    dispatch!(
        "BoxCast2DVerificationFailed",
        me_scene::box_cast_2d_probe::run_if_requested(args, box_cast_2d_replay::run)
    );
    use me_scene::capsule_overlap_2d_probe as overlap;
    dispatch!(
        "CapsuleOverlap2DVerificationFailed",
        overlap::run_if_requested(args, |project, output| {
            capsule_cast_2d_replay::run_fixture(project, output, overlap::SCENE, overlap::LAST_STEP, overlap::Report::collect)
        })
    );
    dispatch!(
        "CapsuleCast2DVerificationFailed",
        me_scene::capsule_cast_2d_probe::run_if_requested(args, capsule_cast_2d_replay::run)
    );
    dispatch!(
        "OverlapPoint2DVerificationFailed",
        me_scene::overlap_point_2d_probe::run_if_requested(args, "cooked-player", overlap_point_2d_replay::run)
    );
    dispatch!(
        "ColliderDistance2DVerificationFailed",
        me_scene::collider_distance_2d_probe::run_if_requested(args, "cooked-player", collider_distance_2d_replay::run)
    );
    dispatch!("ParticleNoiseVerificationFailed", particle_noise_replay::run_if_requested(args));
    dispatch!("ParticleLimitVelocityVerificationFailed", particle_limit_velocity_replay::run_if_requested(args));
    dispatch!("PolygonColliderVerificationFailed", polygon_collider_replay::run_if_requested(args));
    dispatch!("EdgeColliderVerificationFailed", edge_collider_replay::run_if_requested(args));
    dispatch!("SpriteMaskEvidenceFailed", sprite_mask_evidence::run_if_requested(args));
    None
}
