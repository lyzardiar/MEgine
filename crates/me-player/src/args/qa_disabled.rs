//! Minimal desktop-player CLI parser used when `me-player` is built without `qa-harness`.

use std::ffi::OsString;
use std::path::PathBuf;

pub const USAGE: &str = "\
Usage: me-player [--project DIR] [--scene PATH] [--width PIXELS] [--height PIXELS]
                 [--input-overrides PATH] [--hub-result PATH] [--nographics]
                 [--particle-2d-gpu auto|ID[,ID...]] [--no-gpu-timestamps]
                 [--profiler-listen ADDR] [--engine-info]
Headless capture, replay, report, verification and benchmark flags require --features qa-harness.";

pub struct Options {
    pub project: PathBuf,
    pub explicit_project: bool,
    pub explicit_viewport: bool,
    pub nographics: bool,
    pub input_overrides: Option<PathBuf>,
    pub scene: Option<PathBuf>,
    pub width: u32,
    pub height: u32,
    pub no_gpu_timestamps: bool,
    pub profiler_listen: Option<String>,
    pub hub_result: Option<PathBuf>,
    pub particle_2d_gpu: crate::presentation::ParticleGpu2DSelection,
}

impl Options {
    pub fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Option<Self>, String> {
        let mut options = Self {
            project: PathBuf::from("."),
            explicit_project: false,
            explicit_viewport: false,
            nographics: false,
            input_overrides: None,
            scene: None,
            width: 1280,
            height: 720,
            no_gpu_timestamps: false,
            profiler_listen: None,
            hub_result: None,
            particle_2d_gpu: crate::presentation::ParticleGpu2DSelection::None,
        };
        let mut explicit_viewport = false;
        let mut args = args.into_iter().peekable();
        while let Some(flag) = args.next() {
            let flag = flag.to_str().ok_or_else(|| format!("invalid option {flag:?}"))?;
            let mut value = || {
                args.next_if(|arg| !arg.to_string_lossy().starts_with("--"))
                    .ok_or_else(|| format!("{flag} requires a value"))
            };
            match flag {
                "--help" | "-h" => return Ok(None),
                "--project" => {
                    options.project = value()?.into();
                    options.explicit_project = true;
                }
                "--input-overrides" => options.input_overrides = Some(value()?.into()),
                "--scene" => options.scene = Some(value()?.into()),
                "--hub-result" => options.hub_result = Some(value()?.into()),
                "--nographics" => options.nographics = true,
                "--width" => {
                    options.width = dimension(value()?, flag)?;
                    explicit_viewport = true;
                }
                "--height" => {
                    options.height = dimension(value()?, flag)?;
                    explicit_viewport = true;
                }
                "--particle-2d-gpu" => options.particle_2d_gpu.parse_arg(
                    value()?.to_str().ok_or_else(|| format!("{flag} requires valid UTF-8"))?,
                )?,
                "--no-gpu-timestamps" => options.no_gpu_timestamps = true,
                "--profiler-listen" => {
                    if options.profiler_listen.is_some() {
                        return Err(format!("duplicate {flag}"));
                    }
                    let raw = value()?;
                    let addr = raw.to_str().map(str::trim).filter(|addr| !addr.is_empty())
                        .ok_or_else(|| format!("{flag} requires a non-empty bind address, got {raw:?}"))?;
                    options.profiler_listen = Some(addr.to_owned());
                }
                other if is_qa_flag(other) => {
                    return Err(format!("{other} requires building me-player with --features qa-harness"));
                }
                _ => return Err(format!("unknown option {flag}")),
            }
        }
        options.explicit_viewport = explicit_viewport;
        Ok(Some(options))
    }

    pub fn is_headless(&self) -> bool {
        self.nographics
    }
}

fn is_qa_flag(flag: &str) -> bool {
    const EXACT: &[&str] = &[
        "--out",
        "--frames",
        "--warmup-frames",
        "--bench-frames",
        "--dark-room",
        "--simulate-click",
        "--event-script",
        "--benchmark-overhead",
        "--static-mesh-lod-plan",
        "--nav-query-plan",
        "--audio-report",
        "--camera-follow-lifecycle-check",
        "--inline-sprite-package",
        "--polygon-collider-scene",
        "--edge-collider-case",
        "--edge-collider-fixtures",
        "--edge-collider-authored-scene",
        "--area-force-project",
        "--buoyancy-effector-project",
        "--surface-effector-project",
        "--capsule-overlap-project",
        "--capsule-cast-project",
        "--collider-distance-project",
        "--box-cast-project",
    ];
    EXACT.contains(&flag)
        || [
            "--headless-",
            "--verify-",
            "--capture-",
            "--replay-",
            "--prepare-",
            "--gpu-profile-",
            "--platformer-",
            "--frame-debug-",
            "--canvas-",
            "--audio-capture-",
            "--animated-tiles-",
            "--animator-",
            "--camera-follow-",
            "--camera-polygon-",
            "--localization-",
            "--nav-",
            "--particles-3d-",
            "--particle-2d-",
            "--physics-",
            "--rigidbody-2d-",
            "--script-execution-priority-",
            "--sprite-skin-",
        ]
        .iter()
        .any(|prefix| flag.starts_with(prefix))
        || (flag.starts_with("--")
            && ["-report", "-replay", "-capture", "-trace", "-evidence"]
                .iter()
                .any(|suffix| flag.ends_with(suffix)))
}

fn dimension(value: OsString, flag: &str) -> Result<u32, String> {
    value
        .to_str()
        .and_then(|value| value.parse().ok())
        .filter(|&size| size > 0)
        .ok_or_else(|| format!("{flag} requires a positive integer, got {value:?}"))
}
