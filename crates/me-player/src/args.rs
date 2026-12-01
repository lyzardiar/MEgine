use me_base::Vec2;
use std::ffi::OsString;
use std::path::PathBuf;

pub const USAGE: &str = "\
Usage: me-player [--project DIR] [--scene PATH] [--width PIXELS] [--height PIXELS]
                 [--headless-capture [PNG]] [--frame-debug-capture DIR [--replay-step N] [--no-gpu-timestamps]]
                 [--frames N] [[--simulate-click X,Y]... | --canvas-event-script RON]
                 [--physics-2d-joints-state JSON]
                 [--sprite-skin-report JSON]
                 [--platformer-state-report JSON] [--camera-follow-report JSON [--camera-follow-lifecycle-check]]
                 [--audio-report JSON]
                 [--warmup-frames N --bench-frames N]
       me-player --project DIR --nographics --out DIR [--frames N] [--canvas-event-script RON]
Relative scene paths start at --project (default: current directory).
Capture and event script paths are relative to the current directory.
Capture advances N fixed steps (default: 1, 0 captures the initial state).
Frame Debugger writes report.ron and preview.png (default: last step).
Platformer state reports read the live scene after the last fixed step.
BenchmarkRun uses the 2560x1440 offscreen target, with a single PNG after sampling.
Each script entry advances one fixed step. Frame([...]) groups events into that step.
StepMs(N) advances the unscaled Canvas input clock.
Clicks and script pointer events use top-left physical pixels.";

pub struct Options {
    pub project: PathBuf,
    pub scene: Option<PathBuf>,
    pub width: u32,
    pub height: u32,
    pub capture: Option<PathBuf>,
    pub sprite_skin_report: Option<PathBuf>,
    pub frame_debug_capture: Option<PathBuf>,
    pub replay_step: Option<u32>,
    pub no_gpu_timestamps: bool,
    pub nographics: bool,
    pub hub_result: Option<PathBuf>,
    pub frames: u32,
    pub benchmark: Option<BenchmarkFrames>,
    pub physics_2d_joints_state: Option<PathBuf>,
    pub platformer_state_report: Option<PathBuf>,
    pub camera_follow_report: Option<PathBuf>,
    pub audio_report: Option<PathBuf>,
    pub camera_follow_lifecycle_check: bool,
    pub clicks: Vec<Vec2>,
    pub event_script: Option<PathBuf>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BenchmarkFrames {
    pub warmup: u32,
    pub samples: u32,
}

impl Options {
    pub fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Option<Self>, String> {
        Self::parse_with_audio_report(args, std::env::var_os("ME_AUDIO_UE_REPORT").map(PathBuf::from))
    }

    fn parse_with_audio_report(args: impl IntoIterator<Item = OsString>, audio_report: Option<PathBuf>) -> Result<Option<Self>, String> {
        let mut options = Self {
            project: PathBuf::from("."),
            scene: None,
            width: 1280,
            height: 720,
            capture: None,
            sprite_skin_report: None,
            frame_debug_capture: None,
            replay_step: None,
            no_gpu_timestamps: false,
            nographics: false,
            hub_result: None,
            frames: 1,
            benchmark: None,
            physics_2d_joints_state: None,
            platformer_state_report: None,
            camera_follow_report: None,
            audio_report,
            camera_follow_lifecycle_check: false,
            clicks: Vec::new(),
            event_script: None,
        };
        let mut frames = None;
        let mut warmup = None;
        let mut samples = None;
        let mut args = args.into_iter().peekable();
        let mut output_dir: Option<PathBuf> = None;
        while let Some(flag) = args.next() {
            let flag = flag.to_str().ok_or_else(|| format!("invalid option {flag:?}"))?;
            let mut value = || {
                args.next_if(|arg| !arg.to_string_lossy().starts_with("--"))
                    .ok_or_else(|| format!("{flag} requires a value"))
            };
            match flag {
                "--help" | "-h" => return Ok(None),
                "--project" => options.project = value()?.into(),
                "--scene" => options.scene = Some(value()?.into()),
                "--hub-result" => options.hub_result = Some(value()?.into()),
                "--width" => options.width = dimension(value()?, flag)?,
                "--height" => options.height = dimension(value()?, flag)?,
                "--frames" => frames = Some(unsigned_integer(value()?, flag)?),
                "--warmup-frames" => warmup = Some(unsigned_integer(value()?, flag)?),
                "--bench-frames" => samples = Some(dimension(value()?, flag)?),
                "--physics-2d-joints-state" => options.physics_2d_joints_state = Some(value()?.into()),
                "--platformer-state-report" => options.platformer_state_report = Some(value()?.into()),
                "--sprite-skin-report" => options.sprite_skin_report = Some(value()?.into()),
                "--audio-report" => options.audio_report = Some(value()?.into()),
                "--camera-follow-report" => options.camera_follow_report = Some(value()?.into()),
                "--camera-follow-lifecycle-check" => options.camera_follow_lifecycle_check = true,
                "--headless-capture" => {
                    let path = value().unwrap_or_else(|_| "tmp/docs-artifacts/M1/player_pbr.png".into());
                    options.capture = Some(path.into());
                }
                "--frame-debug-capture" => {
                    let dir = value()?;
                    if dir.is_empty() { return Err(format!("{flag} requires an output directory")); }
                    options.frame_debug_capture = Some(dir.into());
                }
                "--replay-step" => options.replay_step = Some(unsigned_integer(value()?, flag)?),
                "--no-gpu-timestamps" => options.no_gpu_timestamps = true,
                "--nographics" => options.nographics = true,
                "--out" => output_dir = Some(value()?.into()),
                "--simulate-click" => options.clicks.push(click_position(value()?)?),
                "--canvas-event-script" => options.event_script = Some(value()?.into()),
                _ => return Err(format!("unknown option {flag}")),
            }
        }
        match (options.nographics, output_dir) {
            (true, Some(dir)) if options.capture.is_none() => options.capture = Some(dir.join("player.png")),
            (true, Some(_)) => return Err("--nographics --out conflicts with --headless-capture".into()),
            (true, None) if options.audio_report.is_some() => {},
            (true, None) => return Err("--nographics requires --out DIR".into()),
            (false, Some(_)) => return Err("--out requires --nographics".into()),
            (false, None) => {}
        }
        match (warmup, samples) {
            (Some(warmup), Some(samples)) => {
                if options.capture.is_none() || [options.width, options.height] != [2560, 1440] {
                    return Err("benchmark requires --headless-capture and a 2560x1440 target".into());
                }
                if frames.is_some() || options.frame_debug_capture.is_some() || options.camera_follow_report.is_some() || options.event_script.is_some() || !options.clicks.is_empty() {
                    return Err("benchmark uses scene auto-replay and conflicts with --frames, --frame-debug-capture and external input".into());
                }
                if warmup.checked_add(samples).is_none() { return Err("benchmark frame count exceeds a 32-bit integer".into()); }
                options.benchmark = Some(BenchmarkFrames { warmup, samples });
            }
            (None, None) => {}
            _ => return Err("--warmup-frames and --bench-frames must be supplied together".into()),
        }
        if options.frame_debug_capture.is_none() {
            if options.replay_step.is_some() { return Err("--replay-step requires --frame-debug-capture".into()); }
            if options.no_gpu_timestamps { return Err("--no-gpu-timestamps requires --frame-debug-capture".into()); }
        }
        if options.event_script.is_some() && !options.clicks.is_empty() {
            return Err("--canvas-event-script conflicts with --simulate-click".into());
        }
        if !options.is_headless() {
            for (used, flag) in [(options.event_script.is_some(), "--canvas-event-script"), (!options.clicks.is_empty(), "--simulate-click"), (frames.is_some(), "--frames")] {
                if used { return Err(format!("{flag} requires --headless-capture or --frame-debug-capture")); }
            }
        }
        if let (Some(report), Some(png)) = (&options.platformer_state_report, &options.capture) && report == png {
            return Err("--platformer-state-report and --headless-capture require distinct output paths".into());
        }
        if let Some(report) = &options.physics_2d_joints_state {
            let capture = options.capture.as_ref().ok_or("--physics-2d-joints-state requires --headless-capture")?;
            if report == capture || options.platformer_state_report.as_ref() == Some(report) {
                return Err("--physics-2d-joints-state requires a distinct output path".into());
            }
            if options.benchmark.is_some() {
                return Err("--physics-2d-joints-state conflicts with benchmark mode".into());
            }
        }
        if let Some(report) = &options.sprite_skin_report {
            let png = options.capture.as_ref().ok_or("--sprite-skin-report requires --headless-capture")?;
            if report == png || options.platformer_state_report.as_ref() == Some(report) || options.physics_2d_joints_state.as_ref() == Some(report) {
                return Err("--sprite-skin-report requires a distinct output path".into());
            }
            if options.benchmark.is_some() { return Err("--sprite-skin-report conflicts with benchmark mode".into()); }
        }
        if let Some(path) = &options.camera_follow_report
            && (options.capture.as_ref() == Some(path) || options.platformer_state_report.is_some()
                || options.physics_2d_joints_state.as_ref() == Some(path) || options.sprite_skin_report.as_ref() == Some(path))
        {
            return Err("--camera-follow-report requires its own output and cannot share --platformer-state-report".into());
        }
        if options.camera_follow_lifecycle_check && (options.camera_follow_report.is_none() || options.event_script.is_some() || !options.clicks.is_empty()) {
            return Err("--camera-follow-lifecycle-check requires --camera-follow-report with fixed steps and no input replay".into());
        }
        if let Some(report) = &options.audio_report {
            if !report.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("json")) { return Err("--audio-report requires a JSON output file".into()); }
            if options.capture.as_ref() == Some(report) || options.frame_debug_capture.is_some() || options.benchmark.is_some()
                || options.physics_2d_joints_state.is_some() || options.platformer_state_report.is_some() || options.sprite_skin_report.is_some()
                || options.camera_follow_report.is_some() || options.event_script.is_some() || !options.clicks.is_empty() {
                return Err("--audio-report runs a fixed audio replay and requires its own output".into());
            }
        }
        if let Some(frames) = frames { options.frames = frames; }
        Ok(Some(options))
    }

    pub fn is_headless(&self) -> bool { self.capture.is_some() || self.frame_debug_capture.is_some() || self.platformer_state_report.is_some() || self.camera_follow_report.is_some() || self.audio_report.is_some() }
}

fn unsigned_integer(value: OsString, flag: &str) -> Result<u32, String> {
    value.to_str().and_then(|value| value.parse().ok())
        .ok_or_else(|| format!("{flag} requires a non-negative 32-bit integer, got {value:?}"))
}

fn dimension(value: OsString, flag: &str) -> Result<u32, String> {
    value.to_str().and_then(|value| value.parse().ok()).filter(|&size| size > 0)
        .ok_or_else(|| format!("{flag} requires a positive integer, got {value:?}"))
}

fn click_position(value: OsString) -> Result<Vec2, String> {
    let position = value.to_str().and_then(|value| {
        let (x, y) = value.split_once(',')?;
        let point = Vec2::new(x.trim().parse().ok()?, y.trim().parse().ok()?);
        point.is_finite().then_some(point)
    });
    position.ok_or_else(|| format!("--simulate-click requires finite coordinates X,Y, got {value:?}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Option<Options>, String> {
        Options::parse_with_audio_report(args.iter().map(OsString::from), None)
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
        assert_eq!(parse(&["--no-gpu-timestamps"]).err().unwrap(), "--no-gpu-timestamps requires --frame-debug-capture");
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
}


#[cfg(test)]
mod audio_report_args_tests {
    use super::*;

    #[test]
    fn audio_report_works_with_cli_and_fixed_host_environment() {
        let cli = Options::parse_with_audio_report(["--nographics", "--audio-report", "audio.json"].map(OsString::from), None).unwrap().unwrap();
        assert!(cli.is_headless());
        assert!(cli.capture.is_none());
        assert_eq!(cli.audio_report.as_deref(), Some(std::path::Path::new("audio.json")));
        let legacy = Options::parse_with_audio_report(
            ["--nographics", "--out", "proof", "--frames", "600"].map(OsString::from), Some("proof/audio-ue.json".into()),
        ).unwrap().unwrap();
        assert!(legacy.is_headless());
        assert_eq!(legacy.audio_report.as_deref(), Some(std::path::Path::new("proof/audio-ue.json")));
        assert_eq!(legacy.frames, 600);
    }

    #[test]
    fn audio_report_rejects_incompatible_modes_and_non_report_destinations() {
        for args in [["--audio-report", "scene.mscene.ron", "--project", "."], ["--audio-report", "audio.json", "--frame-debug-capture", "debug"]] {
            assert!(Options::parse_with_audio_report(args.map(OsString::from), None).is_err());
        }
    }
}
