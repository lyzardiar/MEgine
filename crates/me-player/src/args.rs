use me_base::Vec2;
use std::ffi::OsString;
use std::path::PathBuf;

pub const USAGE: &str = "\
Usage: me-player [--project DIR] [--scene PATH] [--width PIXELS] [--height PIXELS]
                 [--headless-capture [PNG]] [--frame-debug-capture DIR [--replay-step N] [--no-gpu-timestamps]]
                 [--frames N] [[--simulate-click X,Y]... | --canvas-event-script RON]
       me-player --project DIR --nographics --out DIR [--frames N] [--canvas-event-script RON]
Relative scene paths start at --project (default: current directory).
Capture and event script paths are relative to the current directory.
Capture advances N fixed steps (default: 1, 0 captures the initial state).
Frame Debugger writes report.ron and preview.png (default: last step).
Each script entry advances one fixed step. Frame([...]) groups events into that step.
StepMs(N) advances the unscaled Canvas input clock.
Clicks and script pointer events use top-left physical pixels.";

pub struct Options {
    pub project: PathBuf,
    pub scene: Option<PathBuf>,
    pub width: u32,
    pub height: u32,
    pub capture: Option<PathBuf>,
    pub frame_debug_capture: Option<PathBuf>,
    pub replay_step: Option<u32>,
    pub no_gpu_timestamps: bool,
    pub nographics: bool,
    pub hub_result: Option<PathBuf>,
    pub frames: u32,
    pub clicks: Vec<Vec2>,
    pub event_script: Option<PathBuf>,
}

impl Options {
    pub fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Option<Self>, String> {
        let mut options = Self {
            project: PathBuf::from("."),
            scene: None,
            width: 1280,
            height: 720,
            capture: None,
            frame_debug_capture: None,
            replay_step: None,
            no_gpu_timestamps: false,
            nographics: false,
            hub_result: None,
            frames: 1,
            clicks: Vec::new(),
            event_script: None,
        };
        let mut frames = None;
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
            (true, None) => return Err("--nographics requires --out DIR".into()),
            (false, Some(_)) => return Err("--out requires --nographics".into()),
            (false, None) => {}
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
        if let Some(frames) = frames { options.frames = frames; }
        Ok(Some(options))
    }

    pub fn is_headless(&self) -> bool { self.capture.is_some() || self.frame_debug_capture.is_some() }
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
    fn frame_debug_modifiers_require_frame_debug_capture() {
        assert_eq!(parse(&["--headless-capture", "--replay-step", "0"]).err().unwrap(), "--replay-step requires --frame-debug-capture");
        assert_eq!(parse(&["--no-gpu-timestamps"]).err().unwrap(), "--no-gpu-timestamps requires --frame-debug-capture");
    }

    #[test]
    fn normal_capture_keeps_optional_path_and_animation_steps() {
        let options = parse(&["--headless-capture", "--frames", "7", "--simulate-click", "1,2"]).unwrap().unwrap();
        assert_eq!(options.capture, Some(PathBuf::from("tmp/docs-artifacts/M1/player_pbr.png")));
        assert_eq!(options.frames, 7);
        assert_eq!(options.clicks, [Vec2::new(1.0, 2.0)]);
    }
}
