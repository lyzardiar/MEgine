use me_app::App;
use me_scene::{SceneAsset, area_force_2d_probe::{self as probe, ProbeHost}};
use std::{ffi::OsString, path::{Path, PathBuf}};

const VERIFY: &str = "--verify-physics-2d-area-force";

pub(crate) fn run_if_requested(args: &[OsString]) -> Option<Result<(), String>> {
    args.iter().any(|arg| arg == VERIFY).then(|| run(args))
}

fn run(args: &[OsString]) -> Result<(), String> {
    let mut output = None;
    let mut project = None;
    let mut nographics = false;
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let target = match arg.to_str() {
            Some("--nographics") if !nographics => { nographics = true; continue; }
            Some(VERIFY) if output.is_none() => &mut output,
            Some("--area-force-project") if project.is_none() => &mut project,
            _ => return Err(format!("unexpected area-force option {arg:?}")),
        };
        let value = args.next().filter(|value| !value.is_empty() && !value.to_string_lossy().starts_with("--"))
            .ok_or_else(|| format!("missing path for {arg:?}"))?;
        *target = Some(PathBuf::from(value));
    }
    if !nographics { return Err(format!("{VERIFY} requires --nographics")); }
    let output = output.ok_or("missing area-force output directory")?;
    let project = project.unwrap_or_else(|| PathBuf::from(probe::FIXTURE_PROJECT));
    let mut host = PlayerHost { project: &project, app: crate::new_player_app(true), started: false };
    let result = probe::run(&mut host, &project);
    if host.started { crate::end_player_session(&mut host.app); }
    let report = result?;
    std::fs::create_dir_all(&output).map_err(|error| error.to_string())?;
    let path = output.join(probe::REPORT_FILE);
    let json = serde_json::to_vec_pretty(&report).map_err(|error| error.to_string())?;
    std::fs::write(&path, json).map_err(|error| format!("write {}: {error}", path.display()))?;
    probe::validate(&report)?;
    let steps: usize = report.tracks.iter().map(|track| track.steps.len()).sum();
    println!("AreaDirectionalForce2D: {} tracks, {steps} step samples, {}", report.tracks.len(), path.display());
    Ok(())
}

struct PlayerHost<'a> {
    project: &'a Path,
    app: App,
    started: bool,
}

impl ProbeHost for PlayerHost<'_> {
    fn reset(&mut self, scene_path: &Path, scene: &SceneAsset) -> Result<(), String> {
        if self.started { crate::end_player_session(&mut self.app); self.started = false; }
        crate::restore_player_scene(&mut self.app, self.project, scene_path, scene)?;
        crate::begin_player_session(&mut self.app, self.project, None)?;
        self.started = true;
        Ok(())
    }

    fn app(&mut self) -> &mut App { &mut self.app }
}
