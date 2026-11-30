use me_base::Vec2;
use std::ffi::OsString;
use std::path::PathBuf;

pub const USAGE: &str = "\
Usage: me-player [--project DIR] [--scene PATH] [--width PIXELS] [--height PIXELS]
                 [--headless-capture [PNG]] [--frame-debug-capture DIR [--replay-step N]]
                 [--no-gpu-timestamps] [--frames N] [[--simulate-click X,Y]... | --canvas-event-script RON]
Relative scene paths start at --project (default: current directory).
Capture and event script paths are relative to the current directory.
Capture advances N fixed steps (default: 1, 0 captures the initial state).
Frame Debugger writes report.ron and preview.png (default: last step).
Replay events can advance additional steps.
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
            hub_result: None,
            frames: 1,
            clicks: Vec::new(),
            event_script: None,
        };
        let mut frames = None;
        let mut args = args.into_iter().peekable();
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
                "--frames" => frames = Some(non_negative_integer(value()?, flag)?),
                "--headless-capture" => {
                    let path = value().unwrap_or_else(|_| "tmp/docs-artifacts/M1/player_pbr.png".into());
                    options.capture = Some(path.into());
                }
                "--frame-debug-capture" => options.frame_debug_capture = Some(value()?.into()),
                "--replay-step" => options.replay_step = Some(non_negative_integer(value()?, flag)?),
                "--no-gpu-timestamps" => options.no_gpu_timestamps = true,
                "--simulate-click" => options.clicks.push(click_position(value()?)?),
                "--canvas-event-script" => options.event_script = Some(value()?.into()),
                _ => return Err(format!("unknown option {flag}")),
            }
        }
        if options.replay_step.is_some() && options.frame_debug_capture.is_none() {
            return Err("--replay-step requires --frame-debug-capture".into());
        }
        if options.event_script.is_some() && !options.clicks.is_empty() {
            return Err("--canvas-event-script conflicts with --simulate-click".into());
        }
        if !options.is_headless() {
            for (used, flag) in [(options.event_script.is_some(), "--canvas-event-script"), (!options.clicks.is_empty(), "--simulate-click"), (frames.is_some(), "--frames")] {
                if used {
                    return Err(format!("{flag} requires --headless-capture or --frame-debug-capture"));
                }
            }
        }
        if let Some(frames) = frames {
            options.frames = frames;
        }
        Ok(Some(options))
    }

    pub fn is_headless(&self) -> bool { self.capture.is_some() || self.frame_debug_capture.is_some() }
}

fn non_negative_integer(value: OsString, flag: &str) -> Result<u32, String> {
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
