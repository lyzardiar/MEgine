//! Windowless polygon verification using the production Player scene and session loaders.

#[path = "../../me-editor/src/headless_polygon_collider_2d/runtime.rs"]
mod runtime;

use crate::physics_3d_capture::evidence::output_directory_under;
use me_app::App;
use me_project::{Project, Role};
use runtime::{EVIDENCE, FLAG, Host, Result, SAVED_SCENE};
use std::{ffi::OsString, path::{Path, PathBuf}};

pub(crate) fn run_if_requested(args: &[OsString]) -> Option<Result> {
    if !args.iter().any(|arg| arg == FLAG) { return None; }
    let args = args.to_vec();
    Some((|| {
        std::thread::Builder::new().name("polygon-collider-player-proof".into()).stack_size(8 * 1024 * 1024)
            .spawn(move || verify(&args)).map_err(|error| error.to_string())?.join()
            .map_err(|_| "Player polygon proof thread panicked".to_owned())?
    })())
}

fn verify(args: &[OsString]) -> Result {
    let (mut graphics_disabled, mut output, mut saved) = (false, None, None);
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        let target = match arg.to_str() {
            Some("--nographics") => { graphics_disabled = true; continue; }
            Some(FLAG) if output.is_none() => &mut output,
            Some(SAVED_SCENE) if saved.is_none() => &mut saved,
            _ => return Err(format!("unexpected Player polygon verification option {arg:?}")),
        };
        let value = iter.next().filter(|value| !value.is_empty() && !value.to_string_lossy().starts_with("--"))
            .ok_or_else(|| format!("missing path for {arg:?}"))?;
        *target = Some(PathBuf::from(value));
    }
    if !graphics_disabled { return Err(format!("{FLAG} requires --nographics")); }
    let output = output_directory_under(&output.ok_or("missing polygon proof directory")?, EVIDENCE)?;
    let saved = saved.unwrap_or_else(|| output.parent().unwrap_or(&output).join("main/project/assets/restore.mscene.ron"));
    let args: Vec<_> = args.iter().map(|arg| arg.to_string_lossy().into_owned()).collect();
    runtime::run(&mut Player::default(), "player", &output, &saved, &args)
}

#[derive(Default)]
pub(super) struct Player(Option<App>);

impl Player {
    pub(super) fn load(&mut self, root: &Path, scene: &Path) -> Result {
        if let Some(mut previous) = self.0.take() { crate::end_player_session(&mut previous); }
        let project = Project::open(root).map_err(|error| error.to_string())?;
        let relative = scene.strip_prefix(root).map_err(|error| error.to_string())?;
        let scene = project.scene(Some(relative), Role::Player, true).map_err(|error| error.to_string())?;
        let mut app = crate::load_app(&project.root, Some(&scene.absolute), true)?;
        crate::begin_player_session(&mut app, &project.root, Some(project.manifest.script_entry))?;
        self.0 = Some(app);
        Ok(())
    }

    pub(super) fn app(&mut self) -> &mut App { self.0.as_mut().expect("loaded Player session") }
}

impl Host for Player {
    fn load(&mut self, root: &Path, scene: &Path) -> Result { Player::load(self, root, scene) }
    fn app(&mut self) -> &mut App { Player::app(self) }
}

impl Drop for Player {
    fn drop(&mut self) {
        if let Some(app) = &mut self.0 { crate::end_player_session(app); }
    }
}

#[cfg(test)]
#[test]
#[ignore = "directed host replay with a saved Editor PC-07 scene"]
fn polygon_runtime_player() {
    let saved = PathBuf::from(std::env::var_os("ME_POLYGON_SAVED_SCENE").expect("use the Editor PC-07 saved RON"));
    let output = PathBuf::from(std::env::var_os("ME_POLYGON_PROOF_DIR").expect("use a fresh polygon proof directory"));
    std::fs::create_dir_all(&output).unwrap();
    let output = output.canonicalize().unwrap();
    let args = vec!["--nographics".into(), FLAG.into(), output.display().to_string(), SAVED_SCENE.into(), saved.display().to_string()];
    std::thread::Builder::new().stack_size(8 * 1024 * 1024).spawn(move || {
        runtime::run(&mut Player::default(), "player", &output, &saved, &args).unwrap();
    }).unwrap().join().unwrap();
}
