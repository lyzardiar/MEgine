use me_base::Vec2;
use std::ffi::OsString;
use std::path::PathBuf;

pub const USAGE: &str = "\
Usage: me-player [--project DIR] [--scene PATH] [--width PIXELS] [--height PIXELS]
                 [--headless-capture [PNG]] [--frame-debug-capture DIR [--replay-step N]]
                 [--gpu-profile-report JSON [--benchmark-overhead]] [--no-gpu-timestamps]
                 [--frames N] [[--simulate-click X,Y]... | --canvas-event-script RON]
                 [--physics-2d-joints-state JSON]
                 [--sprite-skin-report JSON]
                 [--platformer-state-report JSON] [--camera-follow-report JSON [--camera-follow-lifecycle-check]]
                 [--warmup-frames N --bench-frames N]
       me-player --project DIR --nographics --out DIR [--frames N] [--canvas-event-script RON]
Relative scene paths start at --project (default: current directory).
Capture and event script paths are relative to the current directory.
Capture advances N fixed steps (default: 1, 0 captures the initial state).
Frame Debugger writes report.ron and preview.png (default: last step).
Platformer state reports read the live scene after the last fixed step.
BenchmarkRun uses the 2560x1440 offscreen target, with a single PNG after sampling.
GPU profile reports use an offscreen loop (default: 180 frames); overhead mode uses a fixed schedule.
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
    pub gpu_profile_report: Option<PathBuf>,
    pub benchmark_overhead: bool,
    pub replay_step: Option<u32>,
    pub no_gpu_timestamps: bool,
    pub nographics: bool,
    pub hub_result: Option<PathBuf>,
    pub frames: u32,
    pub benchmark: Option<BenchmarkFrames>,
    pub physics_2d_joints_state: Option<PathBuf>,
    pub platformer_state_report: Option<PathBuf>,
    pub camera_follow_report: Option<PathBuf>,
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
        let mut options = Self {
            project: PathBuf::from("."),
            scene: None,
            width: 1280,
            height: 720,
            capture: None,
            sprite_skin_report: None,
            frame_debug_capture: None,
            gpu_profile_report: None,
            benchmark_overhead: false,
            replay_step: None,
            no_gpu_timestamps: false,
            nographics: false,
            hub_result: None,
            frames: 1,
            benchmark: None,
            physics_2d_joints_state: None,
            platformer_state_report: None,
            camera_follow_report: None,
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
                "--gpu-profile-report" => {
                    let path = value()?;
                    if path.is_empty() { return Err(format!("{flag} requires a JSON output path")); }
                    options.gpu_profile_report = Some(path.into());
                }
                "--benchmark-overhead" => options.benchmark_overhead = true,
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
            (true, None) if options.gpu_profile_report.is_some() => {}
            (true, Some(dir)) if options.capture.is_none() => options.capture = Some(dir.join("player.png")),
            (true, Some(_)) => return Err("--nographics --out conflicts with --headless-capture".into()),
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
        if options.frame_debug_capture.is_none() && options.replay_step.is_some() {
            return Err("--replay-step requires --frame-debug-capture".into());
        }
        options.validate_gpu_profile(frames)?;
        if options.event_script.is_some() && !options.clicks.is_empty() {
            return Err("--canvas-event-script conflicts with --simulate-click".into());
        }
        if !options.is_headless() {
            for (used, flag) in [(options.event_script.is_some(), "--canvas-event-script"), (!options.clicks.is_empty(), "--simulate-click"), (frames.is_some(), "--frames")] {
                if used { return Err(format!("{flag} requires --headless-capture, --frame-debug-capture or --gpu-profile-report")); }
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
        options.frames = frames.unwrap_or(if options.gpu_profile_report.is_some() { 180 } else { 1 });
        Ok(Some(options))
    }

    fn validate_gpu_profile(&self, frames: Option<u32>) -> Result<(), String> {
        if self.gpu_profile_report.is_none() {
            return if self.benchmark_overhead { Err("--benchmark-overhead requires --gpu-profile-report".into()) } else { Ok(()) };
        }
        if self.capture.is_some() || self.frame_debug_capture.is_some() || self.platformer_state_report.is_some()
            || self.camera_follow_report.is_some() || self.physics_2d_joints_state.is_some() || self.sprite_skin_report.is_some()
            || self.event_script.is_some() || !self.clicks.is_empty() || self.benchmark.is_some()
        {
            return Err("--gpu-profile-report requires a standalone fixed-frame run without capture or input replay options".into());
        }
        if frames == Some(0) { return Err("--gpu-profile-report requires at least one frame".into()); }
        if self.benchmark_overhead && (frames.is_some() || self.no_gpu_timestamps || [self.width, self.height] != [1280, 720]) {
            return Err("--benchmark-overhead uses a fixed 1280x720 three-mode schedule; omit --frames and --no-gpu-timestamps".into());
        }
        Ok(())
    }

    pub fn is_headless(&self) -> bool {
        self.capture.is_some() || self.frame_debug_capture.is_some() || self.platformer_state_report.is_some()
            || self.camera_follow_report.is_some() || self.gpu_profile_report.is_some()
    }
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
mod tests;
