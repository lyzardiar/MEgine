//! Navigation queries and fixed-step observations for the standard offscreen Player session.

use me_ecs::World;
use me_scene::navigation::evidence::{Query, Report as Evidence, SAMPLE_STEPS, sample};
use std::{fs, path::{Path, PathBuf}};

pub(crate) struct Report(Evidence);

impl Report {
    pub(crate) fn begin(world: &mut World, scene: Option<&Path>, project: &Path, queries: Vec<Query>) -> Result<Self, String> {
        let scene = scene.ok_or("--nav-state-report requires a scene")?;
        let scene = scene.strip_prefix(project).unwrap_or(scene).to_string_lossy().replace('\\', "/");
        let fixed_dt = world.resource::<me_app::Time>().fixed_dt;
        Evidence::begin(world, scene, fixed_dt, queries).map(Self)
    }

    pub(crate) fn sample(&mut self, world: &mut World, fixed_step: u64, final_step: u64) -> Result<(), String> {
        if fixed_step == final_step || SAMPLE_STEPS.contains(&fixed_step) { self.0.frames.push(sample(world, fixed_step)?); }
        Ok(())
    }

    pub(crate) fn write(&self, path: &Path) -> Result<(), String> {
        let absolute: PathBuf = std::path::absolute(path).map_err(|error| error.to_string())?;
        fs::create_dir_all(absolute.parent().expect("report path has a parent")).map_err(|error| error.to_string())?;
        me_project::atomic_ron(&absolute, &self.0, true).map_err(|error| error.to_string())
    }
}

pub(crate) fn read_queries(path: Option<&Path>) -> Result<Vec<Query>, String> {
    let Some(path) = path else { return Ok(Vec::new()); };
    let bytes = fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    ron::from_str(bytes.trim_start_matches('\u{feff}')).map_err(|error| format!("{}: {error}", path.display()))
}

#[cfg(test)]
mod tests;
