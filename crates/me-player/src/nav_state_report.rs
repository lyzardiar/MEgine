//! Navigation queries and fixed-step observations for the standard offscreen Player session.

use me_ecs::World;
use me_scene::navigation::evidence::{Frame, Query, QueryResult, SAMPLE_STEPS, run_queries, sample};
use serde::{Deserialize, Serialize};
use std::{fs, path::{Path, PathBuf}};

#[derive(Serialize, Deserialize)]
pub(crate) struct Report {
    schema_version: u32,
    scene: String,
    fixed_dt: f32,
    queries: Vec<QueryResult>,
    frames: Vec<Frame>,
}

impl Report {
    pub(crate) fn begin(world: &mut World, scene: Option<&Path>, project: &Path, queries: Vec<Query>) -> Result<Self, String> {
        let scene = scene.ok_or("--nav-state-report requires a scene")?;
        let scene = scene.strip_prefix(project).unwrap_or(scene).to_string_lossy().replace('\\', "/");
        Ok(Self { schema_version: 1, scene, fixed_dt: world.resource::<me_app::Time>().fixed_dt,
            queries: run_queries(world, queries), frames: vec![sample(world, 0)?] })
    }

    pub(crate) fn sample(&mut self, world: &mut World, fixed_step: u64, final_step: u64) -> Result<(), String> {
        if fixed_step == final_step || SAMPLE_STEPS.contains(&fixed_step) { self.frames.push(sample(world, fixed_step)?); }
        Ok(())
    }

    pub(crate) fn write(&self, path: &Path) -> Result<(), String> {
        let absolute: PathBuf = std::path::absolute(path).map_err(|error| error.to_string())?;
        fs::create_dir_all(absolute.parent().expect("report path has a parent")).map_err(|error| error.to_string())?;
        me_project::atomic_ron(&absolute, self, true).map_err(|error| error.to_string())
    }
}

pub(crate) fn read_queries(path: Option<&Path>) -> Result<Vec<Query>, String> {
    let Some(path) = path else { return Ok(Vec::new()); };
    let bytes = fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    ron::from_str(bytes.trim_start_matches('\u{feff}')).map_err(|error| format!("{}: {error}", path.display()))
}

#[cfg(test)]
mod tests;
