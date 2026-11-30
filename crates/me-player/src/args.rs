use me_base::Vec2;
use std::ffi::OsString;
use std::path::PathBuf;

pub const USAGE: &str = "\
Usage: me-player [--project DIR] [--scene PATH] [--width PIXELS] [--height PIXELS]
                 [--headless-capture [PNG]] [--simulate-click X,Y]...
Relative scene paths start at --project (default: current directory).
Capture paths are relative to the current directory. Clicks use top-left physical pixels.";

pub struct Options {
    pub project: PathBuf,
    pub scene: Option<PathBuf>,
    pub width: u32,
    pub height: u32,
    pub capture: Option<PathBuf>,
    pub clicks: Vec<Vec2>,
}

impl Options {
    pub fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Option<Self>, String> {
        let mut options = Self {
            project: PathBuf::from("."),
            scene: None,
            width: 1280,
            height: 720,
            capture: None,
            clicks: Vec::new(),
        };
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
                "--width" => options.width = dimension(value()?, flag)?,
                "--height" => options.height = dimension(value()?, flag)?,
                "--headless-capture" => {
                    let path = value().unwrap_or_else(|_| "tmp/docs-artifacts/M1/player_pbr.png".into());
                    options.capture = Some(path.into());
                }
                "--simulate-click" => options.clicks.push(click_position(value()?)?),
                _ => return Err(format!("unknown option {flag}")),
            }
        }
        if !options.clicks.is_empty() && options.capture.is_none() {
            return Err("--simulate-click requires --headless-capture".into());
        }
        Ok(Some(options))
    }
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
