use super::*;

fn parse(args: &[&str]) -> Result<Option<Options>, String> {
    Options::parse(args.iter().map(OsString::from))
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
fn replay_step_requires_frame_debug_capture_and_timestamps_can_be_disabled_globally() {
    assert_eq!(parse(&["--headless-capture", "--replay-step", "0"]).err().unwrap(), "--replay-step requires --frame-debug-capture");
    let options = parse(&["--no-gpu-timestamps"]).unwrap().unwrap();
    assert!(options.no_gpu_timestamps && !options.is_headless());
}

#[test]
fn gpu_profile_accepts_offscreen_frames_and_explicit_disable() {
    let options = parse(&["--gpu-profile-report", "live.json"]).unwrap().unwrap();
    assert!(options.is_headless() && !options.benchmark_overhead);
    assert_eq!(options.frames, 180);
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
        (&["--gpu-profile-report", ""][..], "requires a JSON output path"),
        (&["--gpu-profile-report", "live.json", "--frames", "0"][..], "requires at least one frame"),
        (&["--gpu-profile-report", "live.json", "--frame-debug-capture", "out"][..], "requires a standalone fixed-frame run"),
        (&["--gpu-profile-report", "bench.json", "--benchmark-overhead", "--frames", "10"][..], "fixed 1280x720 three-mode schedule"),
    ] {
        assert!(parse(args).err().unwrap().contains(expected));
    }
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
