//! Windowless Particle Noise verification using the production Player loader.

#[path = "../../me-editor/src/headless_particles_2d/noise/shared.rs"]
mod shared;

use std::{ffi::OsString, path::{Path, PathBuf}};

const FLAG: &str = "--particle-2d-noise-report";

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
                _ => return Err(format!("unexpected particle noise option {arg:?}")),
            };
            let value = args.next().filter(|arg| !arg.is_empty() && !arg.to_string_lossy().starts_with("--"))
                .ok_or_else(|| format!("missing path for {arg:?}"))?;
            *slot = Some(PathBuf::from(value));
        }
        if !nographics { return Err(format!("{FLAG} requires --nographics")); }
        let project = project.ok_or("missing --project")?;
        let output = output.ok_or("missing particle noise report path")?;
        std::thread::Builder::new().name("particle-noise-player".into()).stack_size(8 * 1024 * 1024)
            .spawn(move || verify(&project, &output).map_err(|error| error.to_string())).map_err(|error| error.to_string())?
            .join().map_err(|_| "particle noise Player worker panicked".to_owned())?
    })())
}

fn verify(root: &Path, output: &Path) -> shared::Result {
    let root = root.canonicalize()?;
    let project = me_project::Project::open(&root)?;
    let startup = project.manifest.startup_scene.as_str();
    let scene = if startup.ends_with(".mscene.bin") { shared::path(&root, &[startup, shared::COOKED])? }
        else { shared::path(&root, &[shared::COOKED])? };
    shared::require(std::fs::read(root.join(scene))?.starts_with(shared::current_magic().as_bytes()), "Player Noise fixture requires a scene cooked with the current MSCENE version")?;
    let script = project.manifest.script_entry;
    shared::verify(&root, scene, output, "Player", |relative| {
        let mut app = crate::load_app(&root, Some(Path::new(relative)), true)?;
        app.world.resource_mut::<me_app::Time>().fixed_dt = shared::STEP;
        crate::begin_player_session(&mut app, &root, Some(script.clone()))?;
        Ok(app)
    }, |_| Ok(()))
}
