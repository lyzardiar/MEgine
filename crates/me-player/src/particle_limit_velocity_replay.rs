//! Headless replay through the Native Player scene and session loaders.

use me_scene::particle_limit_velocity_evidence::{self as evidence, COOKED, DT};
use std::{ffi::OsString, path::PathBuf};

const FLAG: &str = "--particle-2d-limit-velocity-report";

pub(crate) fn run_if_requested(args: &[OsString]) -> Option<Result<(), String>> {
    if !args.iter().any(|arg| arg == FLAG) { return None; }
    Some((|| {
        let (mut nographics, mut project, mut output) = (false, None, None);
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            let slot = match arg.to_str() {
                Some("--nographics") if !nographics => { nographics = true; continue; }
                Some("--project") if project.is_none() => &mut project,
                Some(FLAG) if output.is_none() => &mut output,
                _ => return Err(format!("unexpected PLV option {arg:?}")),
            };
            let value = args.next().filter(|arg| !arg.is_empty() && !arg.to_string_lossy().starts_with("--"))
                .ok_or_else(|| format!("missing path for {arg:?}"))?;
            *slot = Some(PathBuf::from(value));
        }
        if !nographics { return Err(format!("{FLAG} requires --nographics")); }
        let project = project.ok_or("missing --project")?;
        let output = output.ok_or("missing PLV report path")?;
        std::thread::Builder::new().name("particle-limit-velocity-player".into()).stack_size(8 * 1024 * 1024)
            .spawn(move || verify(project, output).map_err(|error| error.to_string())).map_err(|error| error.to_string())?
            .join().map_err(|_| "PLV Player worker panicked".to_owned())?
    })())
}

fn verify(project: PathBuf, output: PathBuf) -> evidence::Result {
    let root = project.canonicalize()?;
    let project = me_project::Project::open(&root)?;
    let relative = std::path::Path::new(COOKED);
    evidence::require(std::fs::read(root.join(relative))?.starts_with(format!("MSCENE{}", me_scene::SCENE_SCHEMA_VERSION).as_bytes()),
        "PLV Player requires the current Cook archive")?;
    let report = evidence::replay(|| {
        let mut app = crate::load_app(&root, Some(relative), true)?;
        app.world.resource_mut::<me_app::Time>().fixed_dt = DT;
        crate::begin_player_session(&mut app, &root, Some(project.manifest.script_entry.clone()))?;
        Ok(app)
    })?;
    evidence::write_report(&output, "Player", report)
}
