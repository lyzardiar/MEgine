//! Windowless CO-01 through CO-07 verification through the production Player loaders.

#[path = "../../me-editor/src/headless_composite_collider_2d/shared.rs"]
mod shared;
#[path = "../../me-editor/src/headless_composite_collider_2d/runtime.rs"]
mod runtime;
mod co_runtime;

use crate::physics_3d_capture::evidence::{Result, output_directory_under, require, write_json};
use crate::polygon_collider_replay::Player;
use me_app::App;
use runtime::{EVIDENCE, FLAG};
use std::{ffi::OsString, path::{Path, PathBuf}};

const SAVED_RON: &str = "--composite-collider-saved-ron";
const SAVED_BIN: &str = "--composite-collider-saved-bin";

pub(crate) fn run_if_requested(args: &[OsString]) -> Option<Result> {
    if !args.iter().any(|arg| arg == FLAG) { return None; }
    Some((|| {
        let (output, saved_ron, saved_bin) = parse(args)?;
        let output = output_directory_under(&output, EVIDENCE)?;
        let args: Vec<_> = args.iter().map(|arg| arg.to_string_lossy().into_owned()).collect();
        std::thread::Builder::new().name("composite-collider-player-proof".into()).stack_size(8 * 1024 * 1024)
            .spawn(move || {
                let mut player = Player::default();
                let archive = co_runtime::run(&mut player, &output, &saved_ron, &saved_bin);
                let runtime = runtime::run(&mut player, "player", &output, &args);
                match (archive, runtime) {
                    (Err(archive), Err(runtime)) => Err(format!("{archive}\n{runtime}")),
                    (archive, runtime) => archive.and(runtime),
                }
            }).map_err(message)?
            .join().map_err(|_| "Player composite proof thread panicked".to_owned())?
    })())
}

impl runtime::Host for Player {
    fn load(&mut self, root: &Path, scene: &Path) -> Result { Player::load(self, root, scene) }
    fn app(&mut self) -> &mut App { Player::app(self) }
}

fn parse(args: &[OsString]) -> Result<(PathBuf, PathBuf, PathBuf)> {
    let (mut graphics_disabled, mut output, mut ron, mut bin) = (false, None, None, None);
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        let target = match arg.to_str() {
            Some("--nographics") if !graphics_disabled => { graphics_disabled = true; continue; }
            Some(FLAG) if output.is_none() => &mut output,
            Some(SAVED_RON) if ron.is_none() => &mut ron,
            Some(SAVED_BIN) if bin.is_none() => &mut bin,
            _ => return Err(format!("unexpected Player composite verification option {arg:?}")),
        };
        let value = iter.next().filter(|value| !value.is_empty() && !value.to_string_lossy().starts_with("--"))
            .ok_or_else(|| format!("missing path for {arg:?}"))?;
        *target = Some(PathBuf::from(value));
    }
    require(graphics_disabled, || format!("{FLAG} requires --nographics"))?;
    Ok((output.ok_or("missing composite proof directory")?, ron.ok_or(format!("missing {SAVED_RON}"))?, bin.ok_or(format!("missing {SAVED_BIN}"))?))
}

fn message(error: impl std::fmt::Display) -> String { error.to_string() }
