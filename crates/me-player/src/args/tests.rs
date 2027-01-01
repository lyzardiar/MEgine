use super::*;

#[test]
fn parses_action_replay_and_explicit_overrides() {
    let options = parse(&["--headless-capture", "frame.png", "--event-script", "reopen-k.ron", "--input-overrides", "local save/f16.ron"]).unwrap().unwrap();
    assert_eq!(options.event_script.as_deref(), Some(std::path::Path::new("reopen-k.ron")));
    assert_eq!(options.input_overrides.as_deref(), Some(std::path::Path::new("local save/f16.ron")));
    assert!(parse(&["--input-overrides", "--nographics"]).is_err());
}

#[test]
fn canvas_replay_control_is_opt_in_and_owns_the_frame_schedule() {
    let normal = ["--headless-capture", "frame.png", "--canvas-event-script", "input.ron"];
    let options = parse(&normal).unwrap().unwrap();
    assert!(options.canvas_replay_control.is_none());
    assert_eq!(options.frames, 1);
    let controlled = [normal.as_slice(), &["--canvas-replay-control", "run.json"]].concat();
    let options = parse(&controlled).unwrap().unwrap();
    assert_eq!(options.canvas_replay_control, Some(PathBuf::from("run.json")));
    assert_eq!(options.frames, 0);
    for extra in [["--frames", "1"], ["--canvas-event-trigger-report", "events.jsonl"], ["--simulate-click", "0,0"], ["--animator-step-events", "steps.json"]] {
        assert!(parse(&[controlled.as_slice(), &extra].concat()).is_err(), "{extra:?}");
    }
    assert!(parse(&["--canvas-replay-control", "run.json"]).is_err());
    assert!(parse(&["--headless-capture", "run.json", "--canvas-event-script", "input.ron", "--canvas-replay-control", "run.json"]).is_err());
}

fn parse(args: &[&str]) -> Result<Option<Options>, String> {
    Options::parse_with_audio_report(args.iter().map(OsString::from), None)
}

#[test]
fn headless_audio_capture_selects_audio_only_mode() {
    let options = parse(&["--headless-audio-capture", "out/take.WAV", "--frames", "12"]).unwrap().unwrap();
    assert!(options.is_headless());
    assert_eq!(options.frames, 12);
    assert_eq!(options.audio_capture, Some(PathBuf::from("out/take.WAV")));
    assert!(parse(&["--nographics", "--headless-audio-capture", "take.wav"]).is_ok());
    for args in [
        &["--headless-audio-capture", "--frames", "1"][..],
        &["--headless-audio-capture", "take.png"],
        &["--headless-audio-capture", "take.wav", "--frames", "-1"],
        &["--headless-audio-capture", "take.wav", "--headless-capture"],
        &["--headless-audio-capture", "take.wav", "--audio-report", "report.json"],
    ] {
        assert!(parse(args).is_err(), "accepted {args:?}");
    }
}

#[test]
fn fixed_step_audio_capture_pairs_distinct_json_paths() {
    let capture = ["--headless-audio-capture", "take.wav"];
    let actions = ["--audio-capture-actions", "actions.json"];
    let report = ["--audio-capture-report", "report.json"];
    let options = parse(&[capture, actions, report].concat()).unwrap().unwrap();
    assert!(options.is_headless());
    assert_eq!(options.audio_capture_actions, Some("actions.json".into()));
    assert_eq!(options.audio_capture_report, Some("report.json".into()));
    assert!(parse(&[actions, report].concat()).is_err());
    assert!(parse(&[capture, actions].concat()).is_err());
    assert!(parse(&[capture, report].concat()).is_err());
    assert!(parse(&[capture, actions, ["--audio-capture-report", "./actions.json"]].concat()).is_err());
}

#[test]
fn particles_3d_report_requires_a_distinct_json_and_normal_headless_schedule() {
    let missing = parse(&["--particles-3d-report", "--headless-capture"]).err().unwrap();
    assert!(missing.contains(".json output file"), "{missing}");
    assert!(parse(&["--particles-3d-report", "frame.txt"]).err().unwrap().contains(".json output file"));
    assert!(parse(&["--particles-3d-report", "frame.json", "--frames", "0"]).err().unwrap().contains("requires --headless-capture"));
    assert!(parse(&["--particles-3d-report", "frame.json", "--headless-capture", "./frame.json"]).err().unwrap().contains("distinct output path"));
    #[cfg(windows)]
    assert!(parse(&["--particles-3d-report", "frame.json", "--headless-capture", "FRAME.JSON"]).err().unwrap().contains("distinct output path"));
    assert!(parse(&["--particles-3d-report", "frame.json", "--headless-capture", "image.png", "--simulate-click", "1,2"])
        .err().unwrap().contains("continuous --frames N"));
    let options = parse(&["--particles-3d-report", "frame.JSON", "--headless-capture", "image.png", "--frames", "0"]).unwrap().unwrap();
    assert_eq!((options.frames, options.particles_3d_report), (0, Some("frame.JSON".into())));
}

#[test]
fn rigidbody_2d_interpolation_report_requires_cooked_project_and_headless_schedule() {
    let replay = ["--rigidbody-2d-interpolation-report", "evidence/player"];
    let args = [&replay[..], &["--nographics", "--project", "cooked"]].concat();
    let options = parse(&args).unwrap().unwrap();
    assert!(options.is_headless());
    assert_eq!(options.rigidbody_2d_interpolation_report, Some("evidence/player".into()));
    assert_eq!([options.width, options.height], me_scene::rigidbody_2d_interpolation_probe::OUTPUT_SIZE);
    assert!(parse(&[&replay[..], &["--nographics"]].concat()).is_err());
    assert!(parse(&[&replay[..], &["--project", "cooked"]].concat()).is_err());
    assert!(parse(&[&args[..], &["--frames", "1"]].concat()).is_err());
    assert!(parse(&[&args[..], &["--headless-capture", "frame.png"]].concat()).is_err());
}

#[test]
fn physics_2d_mvp_report_uses_only_the_cooked_startup_scene() {
    let args = ["--nographics", "--project", "cooked", "--physics-2d-mvp-report", "evidence/player.json"];
    let options = parse(&args).unwrap().unwrap();
    assert!(options.is_headless());
    assert_eq!(options.physics_2d_mvp_report, Some("evidence/player.json".into()));
    assert!(parse(&args[1..]).is_err());
    assert!(parse(&[&args[..], &["--scene", "other.mscene.bin"]].concat()).is_err());
    assert!(parse(&[&args[..], &["--rigidbody-2d-interpolation-report", "other"]].concat()).is_err());
}

#[test]
fn aspect_probe_report_requires_capture_script_and_json_path() {
    let probe = ["--headless-capture", "player.png", "--canvas-event-script", "probe.ron", "--canvas-aspect-report"];
    let options = parse(&[&probe[..], &["frame.json"]].concat()).unwrap().unwrap();
    assert_eq!(options.canvas_aspect_report, Some("frame.json".into()));
    assert_eq!(options.frames, 0);
    assert!(parse(&[&probe[..], &["frame.png"]].concat()).is_err());
    assert!(parse(&["--canvas-aspect-report", "frame.json", "--canvas-event-script", "probe.ron"]).is_err());
    assert!(parse(&["--canvas-aspect-report", "frame.json", "--headless-capture", "player.png"]).is_err());
}

#[test]
fn screen_reader_replay_is_headless_and_requires_both_paths() {
    let flags = ["--canvas-screen-reader-script", "replay.ron", "--canvas-screen-reader-report", "report.json"];
    for graphics in [&[][..], &["--nographics"][..]] {
        let options = parse(&[&flags[..], graphics].concat()).unwrap().unwrap();
        assert!(options.is_headless());
        assert_eq!(options.frames, 0);
        let replay = options.screen_reader_replay.unwrap();
        assert_eq!(replay.script, PathBuf::from("replay.ron"));
        assert_eq!(replay.report, PathBuf::from("report.json"));
        assert!(!replay.evidence);
    }
    assert!(parse(&flags[..2]).is_err());
    assert!(parse(&flags[2..]).is_err());
    assert!(parse(&["--canvas-screen-reader-evidence"]).is_err());
    assert!(parse(&[&flags[..], &["--canvas-event-script", "input.ron"]].concat()).is_err());
}

#[test]
fn animated_tiles_report_uses_one_exclusive_sixty_step_replay() {
    let options = parse(&["--animated-tiles-report", "proof", "--nographics", "--width", "320", "--height", "180"]).unwrap().unwrap();
    assert!(options.is_headless());
    assert_eq!(options.animated_tiles_report, Some(PathBuf::from("proof")));
    assert_eq!((options.frames, options.width, options.height), (60, 320, 180));
    assert!(options.capture.is_none());

    let base = ["--nographics", "--animated-tiles-report", "proof"];
    for extra in [
        &["--out", "cold"][..], &["--headless-capture", "cold.png"], &["--frames", "0"],
        &["--canvas-event-script", "inputs.ron"], &["--frame-debug-capture", "graph"], &["--simulate-click", "1,1"],
        &["--camera-follow-report", "camera.json"],
    ] {
        assert!(parse(&base.into_iter().chain(extra.iter().copied()).collect::<Vec<_>>()).is_err(), "{extra:?}");
    }
    assert!(parse(&["--animated-tiles-report", "proof"]).is_err());
    assert!(parse(&["--nographics", "--animated-tiles-report", ""]).is_err());
    assert!(parse(&["--nographics", "--animated-tiles-report"]).is_err());
    assert!(parse(&["--nographics", "--animated-tiles-report", "proof", "--frames", "60"]).is_ok());
    let with_out = parse(&["--nographics", "--out", "proof", "--animated-tiles-report", "proof"]).unwrap().unwrap();
    assert!(with_out.capture.is_none());
    assert_eq!(with_out.animated_tiles_report, Some(PathBuf::from("proof")));

    let cold = parse(&["--nographics", "--out", "cold", "--frames", "0"]).unwrap().unwrap();
    assert_eq!(cold.capture, Some(PathBuf::from("cold").join("player.png")));
    assert_eq!(cold.frames, 0);
    assert!(cold.animated_tiles_report.is_none());
}

#[test]
fn frame_debug_defaults_to_last_step_and_timestamp_detection() {
    let options = parse(&["--frame-debug-capture", "debug output"]).unwrap().unwrap();
    assert!(options.is_headless());
    assert_eq!(options.frame_debug_capture, Some(PathBuf::from("debug output")));
    assert_eq!(options.replay_step, None);
    assert!(!options.no_gpu_timestamps);
}

#[test]
fn frame_debug_and_normal_capture_can_share_fixed_steps() {
    let options = parse(&["--headless-capture", "normal.png", "--frame-debug-capture", "debug", "--replay-step", "0", "--no-gpu-timestamps", "--frames", "0"]).unwrap().unwrap();
    assert_eq!(options.capture, Some(PathBuf::from("normal.png")));
    assert_eq!(options.replay_step, Some(0));
    assert_eq!(options.frames, 0);
    assert!(options.no_gpu_timestamps);
}

#[test]
fn frame_debug_rejects_missing_and_invalid_values() {
    for (args, expected) in [
        (&["--frame-debug-capture"][..], "--frame-debug-capture requires a value"),
        (&["--frame-debug-capture", ""][..], "requires an output directory"),
        (&["--frame-debug-capture", "--no-gpu-timestamps"][..], "--frame-debug-capture requires a value"),
        (&["--frame-debug-capture", "debug", "--replay-step"][..], "--replay-step requires a value"),
        (&["--frame-debug-capture", "debug", "--replay-step", "-1"][..], "requires a non-negative 32-bit integer"),
        (&["--frame-debug-capture", "debug", "--replay-step", "4294967296"][..], "requires a non-negative 32-bit integer"),
    ] {
        assert!(parse(args).err().unwrap().contains(expected));
    }
}

#[test]
fn frame_debug_modifiers_require_frame_debug_capture() {
    assert_eq!(parse(&["--headless-capture", "--replay-step", "0"]).err().unwrap(), "--replay-step requires --frame-debug-capture");
    assert!(parse(&["--no-gpu-timestamps"]).unwrap().unwrap().no_gpu_timestamps);
}

#[test]
fn static_mesh_lod_plan_uses_the_headless_capture_and_replay_flags() {
    let options = parse(&["--static-mesh-lod-plan", "plan.json", "--headless-capture", "frame.png", "--frame-debug-capture", "debug", "--replay-step", "0"]).unwrap().unwrap();
    assert!(options.is_headless());
    assert_eq!(options.static_mesh_lod_plan.as_deref(), Some(std::path::Path::new("plan.json")));
    assert_eq!(options.replay_step, Some(0));
    assert!(parse(&["--static-mesh-lod-plan", "plan.json"]).is_err());
    assert!(parse(&["--static-mesh-lod-plan", "plan.json", "--headless-capture", "frame.png", "--frames", "0"]).is_err());
}

#[test]
fn platformer_accepts_spec_benchmark_and_zero_step_report() {
    let options = parse(&["--project", "test project", "--scene", "assets/canvas-platformer-sample/scenes/BenchmarkRun.mscene.ron",
        "--width", "2560", "--height", "1440", "--warmup-frames", "120", "--bench-frames", "600", "--headless-capture", "final.png"]).unwrap().unwrap();
    assert_eq!(options.benchmark, Some(BenchmarkFrames { warmup: 120, samples: 600 }));
    assert_eq!(options.capture, Some(PathBuf::from("final.png")));
    let options = parse(&["--platformer-state-report", "f0.json", "--frames", "0", "--canvas-event-script", "input.ron"]).unwrap().unwrap();
    assert!(options.is_headless());
    assert_eq!(options.frames, 0);
    assert_eq!(options.event_script, Some(PathBuf::from("input.ron")));
    assert_eq!(options.platformer_state_report, Some(PathBuf::from("f0.json")));
}

#[test]
fn platformer_rejects_invalid_benchmark_combinations() {
    let base = ["--headless-capture", "final.png", "--width", "2560", "--height", "1440"];
    for (tail, error) in [
        (&["--warmup-frames", "120"][..], "must be supplied together"),
        (&["--warmup-frames", "120", "--bench-frames", "0"][..], "positive integer"),
        (&["--warmup-frames", "4294967295", "--bench-frames", "1"][..], "exceeds a 32-bit integer"),
        (&["--warmup-frames", "120", "--bench-frames", "600", "--frames", "0"][..], "conflicts with --frames"),
        (&["--warmup-frames", "120", "--bench-frames", "600", "--height", "720"][..], "2560x1440 target"),
        (&["--platformer-state-report", "final.png"][..], "distinct output paths"),
    ] {
        assert!(parse(&[&base[..], tail].concat()).err().unwrap().contains(error));
    }
}

#[test]
fn normal_capture_keeps_optional_path_and_animation_steps() {
    let options = parse(&["--headless-capture", "--frames", "7", "--simulate-click", "1,2"]).unwrap().unwrap();
    assert_eq!(options.capture, Some(PathBuf::from("tmp/docs-artifacts/M1/player_pbr.png")));
    assert_eq!(options.frames, 7);
    assert_eq!(options.clicks, [Vec2::new(1.0, 2.0)]);
}

#[test]
fn subemitter_report_accepts_zero_step_and_rejects_other_replay_modes() {
    let base = ["--particle-2d-subemitters-report", "proof.json", "--scene", "case.mscene.ron"];
    let options = parse(&[&base[..], &["--nographics", "--frames", "0", STEP_BUDGET, "2", SESSION_CAPACITY, "0", COLLISION_QUERY_BUDGET, "0"]].concat())
        .unwrap().unwrap();
    assert!(options.is_headless());
    assert_eq!(options.frames, 0);
    assert!(options.capture.is_none());
    assert!(!options.particle_2d_budgets.is_default());
    for extra in [
        &["--canvas-event-script", "events.ron"][..], &["--simulate-click", "1,1"], &["--particle-2d-collision-report", "proof.json"],
        &["--canvas-screen-reader-script", "events.ron", "--canvas-screen-reader-report", "reader.json"],
        &[STEP_BUDGET, "4097"], &[STEP_BUDGET, "1", STEP_BUDGET, "2"],
    ] {
        assert!(parse(&[&base[..], extra].concat()).is_err(), "{extra:?}");
    }
    assert!(parse(&base[..2]).is_err());
    assert!(parse(&[STEP_BUDGET, "2"]).is_err());
    assert!(parse(&[&base[..], &["--particle-2d-collision-report", "old.json"]].concat()).is_ok());
    let legacy = parse(&["--particle-2d-collision-report", "old.json", "--frames", "0"]).unwrap().unwrap();
    assert!(legacy.is_headless());
    assert!(legacy.particle_2d_subemitters_report.is_none());
}

#[test]
fn gpu_profile_accepts_offscreen_frames_and_explicit_disable() {
    let options = parse(&["--gpu-profile-report", "live.json"]).unwrap().unwrap();
    assert!(options.is_headless() && !options.benchmark_overhead && !options.gpu_profile_sync);
    assert_eq!(options.frames, 180);
    assert_eq!(options.gpu_profile_max_in_flight, None);
    let bounded = parse(&["--gpu-profile-report", "bounded.json", "--gpu-profile-max-in-flight", "3"]).unwrap().unwrap();
    assert_eq!(bounded.gpu_profile_max_in_flight, Some(3));
    let sync = parse(&["--gpu-profile-report", "paced.json", "--gpu-profile-sync", "--frames", "12"]).unwrap().unwrap();
    assert!(sync.is_headless() && sync.gpu_profile_sync && sync.frames == 12);
    let options = parse(&["--gpu-profile-report", "disabled.json", "--nographics", "--no-gpu-timestamps", "--frames", "3"]).unwrap().unwrap();
    assert_eq!(options.frames, 3);
    assert!(options.no_gpu_timestamps && options.capture.is_none());
    let options = parse(&["--gpu-profile-report", "bench.json", "--benchmark-overhead"]).unwrap().unwrap();
    assert!(options.benchmark_overhead && options.is_headless());
}

#[test]
fn gpu_profile_rejects_ambiguous_or_empty_measurements() {
    for (args, expected) in [
        (&["--benchmark-overhead"][..], "requires --gpu-profile-report"),
        (&["--gpu-profile-sync"][..], "requires --gpu-profile-report"),
        (&["--gpu-profile-max-in-flight", "2"][..], "requires --gpu-profile-report"),
        (&["--gpu-profile-report", "test.json", "--gpu-profile-max-in-flight", "0"][..], "positive integer"),
        (&["--gpu-profile-report", "test.json", "--gpu-profile-max-in-flight", "4294967295"][..], "history capacity"),
        (&["--gpu-profile-report", "test.json", "--gpu-profile-max-in-flight", "2", "--gpu-profile-sync"][..], "without --gpu-profile-sync"),
        (&["--gpu-profile-report", "test.json", "--gpu-profile-max-in-flight", "2", "--benchmark-overhead"][..], "without --gpu-profile-sync"),
        (&["--gpu-profile-report", "paced.json", "--benchmark-overhead", "--gpu-profile-sync"][..], "without --benchmark-overhead"),
        (&["--gpu-profile-report", ""][..], "requires a JSON output path"),
        (&["--gpu-profile-report", "live.json", "--frames", "0"][..], "requires at least one frame"),
        (&["--gpu-profile-report", "live.json", "--frame-debug-capture", "out"][..], "requires a standalone fixed-frame run"),
        (&["--gpu-profile-report", "bench.json", "--benchmark-overhead", "--frames", "10"][..], "fixed 1280x720 three-mode schedule"),
    ] {
        assert!(parse(args).err().unwrap().contains(expected));
    }
}

#[test]
fn player_gpu_particle_args_support_auto_multi_and_reject_conflicts() {
    use crate::presentation::ParticleGpu2DSelection as Sel;
    assert_eq!(parse(&[]).unwrap().unwrap().particle_2d_gpu, Sel::None);
    assert_eq!(parse(&["--particle-2d-gpu", "4294967296"]).unwrap().unwrap().particle_2d_gpu, Sel::RecordIds(vec![1 << 32]));
    assert_eq!(parse(&["--particle-2d-gpu", "42,99"]).unwrap().unwrap().particle_2d_gpu, Sel::RecordIds(vec![42, 99]));
    assert_eq!(parse(&["--particle-2d-gpu", "42", "--particle-2d-gpu", "99"]).unwrap().unwrap().particle_2d_gpu, Sel::RecordIds(vec![42, 99]));
    assert_eq!(parse(&["--particle-2d-gpu", "1, 2", "--particle-2d-gpu", "3"]).unwrap().unwrap().particle_2d_gpu, Sel::RecordIds(vec![1, 2, 3]));
    assert_eq!(parse(&["--particle-2d-gpu", "auto"]).unwrap().unwrap().particle_2d_gpu, Sel::Auto);
    assert_eq!(parse(&["--particle-2d-gpu", "AUTO"]).unwrap().unwrap().particle_2d_gpu, Sel::Auto);
    for args in [
        &["--particle-2d-gpu"][..],
        &["--particle-2d-gpu", ""],
        &["--particle-2d-gpu", "-1"],
        &["--particle-2d-gpu", "foo"],
        &["--particle-2d-gpu", "42,"],
        &["--particle-2d-gpu", "42,,99"],
        &["--particle-2d-gpu", "18446744073709551616"],
        &["--particle-2d-gpu", "42,42"],
        &["--particle-2d-gpu", "42", "--particle-2d-gpu", "42"],
        &["--particle-2d-gpu", "auto", "--particle-2d-gpu", "auto"],
        &["--particle-2d-gpu", "auto", "--particle-2d-gpu", "42"],
        &["--particle-2d-gpu", "42,auto"],
        &["--particle-2d-gpu", "42", "--headless-capture", "proof.png"],
        &["--particle-2d-gpu", "auto", "--nographics", "--out", "tmp"],
        &["--particle-2d-gpu", "42", "--frame-debug-capture", "proof"],
        &["--particle-2d-gpu", "42", "--gpu-profile-report", "proof.json"],
    ] {
        assert!(parse(args).is_err(), "{args:?}");
    }
}
