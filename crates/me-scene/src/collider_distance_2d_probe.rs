use me_app::App;
use me_ecs::{Entity, LocalTransform, SceneRecordId};
use me_physics::{BodyKind, Collider2D, PhysicsWorld2D, RigidBody2D, world2d::collider_distance_replay};
use serde::Serialize;
use std::{ffi::OsString, fs, path::{Path, PathBuf}};

pub use collider_distance_replay::Report;
pub const SCENE: &str = "assets/scenes/Main.mscene.ron";
const VERIFY: &str = "--verify-physics-2d-collider-distance";
const PROJECT: &str = "--collider-distance-project";

#[derive(Serialize)]
struct Receipt<'a> {
    schema: &'static str,
    side: &'static str,
    #[serde(flatten)]
    report: &'a Report,
}

pub fn replay(app: &mut App, step_once: impl FnOnce(&mut App)) -> Result<Report, String> {
    let world = &mut app.world;
    let mut query = world.query::<(Entity, &SceneRecordId, &LocalTransform, &Collider2D)>();
    let mut find = |id| {
        let mut candidates = query.iter(world).filter(|(_, stable_id, _, _)| stable_id.0 == id);
        let (entity, _, _, _) = candidates.next().ok_or_else(|| format!("CD2-07 missing fixture collider {id}"))?;
        if candidates.next().is_some() { return Err(format!("CD2-07 duplicate fixture collider {id}")); }
        Ok(entity)
    };
    let [a, b] = [find(701)?, find(702)?];
    let body = world.get::<RigidBody2D>(b).ok_or("CD2-07 missing fixture rigid body")?;
    if !body.enabled || body.kind != BodyKind::KinematicPosition || body.linear_velocity != [64.0, 0.0] {
        return Err("CD2-07 requires an enabled position-kinematic rigid body with velocity (64, 0)".into());
    }
    if !world.contains_resource::<PhysicsWorld2D>() { return Err("CD2-07 missing active 2D physics world".into()); }
    Ok(collider_distance_replay::run(app, [a, b], step_once))
}

pub fn run_if_requested(args: &[OsString], side: &'static str, run: impl FnOnce(&Path, &Path) -> Result<Report, String>) -> Option<Result<(), String>> {
    if !args.iter().any(|arg| arg == VERIFY) { return None; }
    Some((|| {
        let (project, output) = parse(args)?;
        fs::create_dir_all(&output).map_err(|error| error.to_string())?;
        let report = run(&project, &output)?;
        let path = output.join("collider-distance-2d.json");
        let receipt = Receipt { schema: "me-collider-distance-2d/v1", side, report: &report };
        let bytes = serde_json::to_vec_pretty(&receipt).map_err(|error| error.to_string())?;
        fs::write(&path, bytes).map_err(|error| format!("write {}: {error}", path.display()))?;
        if !report.errors.is_empty() {
            return Err(format!("{} CD2 checks failed, see {}", report.errors.len(), path.display()));
        }
        println!("{side}: {} CD2 pairs verified in {}", collider_distance_replay::PAIR_COUNT, path.display());
        Ok(())
    })())
}

fn parse(args: &[OsString]) -> Result<(PathBuf, PathBuf), String> {
    let (mut project, mut output, mut headless) = (None, None, false);
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let target = match arg.to_str() {
            Some("--nographics") if !headless => { headless = true; continue; }
            Some(VERIFY) if output.is_none() => &mut output,
            Some(PROJECT) if project.is_none() => &mut project,
            _ => return Err(format!("unexpected CD2 option {arg:?}")),
        };
        let value = args.next().filter(|arg| !arg.is_empty() && !arg.to_string_lossy().starts_with("--"));
        *target = Some(PathBuf::from(value.ok_or_else(|| format!("missing path for {arg:?}"))?));
    }
    if !headless { return Err(format!("{VERIFY} requires --nographics")); }
    Ok((project.ok_or("missing CD2 fixture project")?, output.ok_or("missing CD2 output directory")?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::{SceneAsset, decode_scene_bin, encode_scene_bin, try_restore_scene_snapshot};

    #[test]
    fn collider_distance_2d_source_and_binary_replay() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/physics-2d-collider-distance").join(SCENE);
        let source = crate::format::load_fixture_ron_as_current(&path).unwrap();
        let binary = decode_scene_bin(&encode_scene_bin(&source).unwrap()).unwrap();
        let run = |scene: &SceneAsset| {
            let mut app = App::new();
            app.add_plugin(me_physics::PhysicsPlugin).add_plugin(crate::tilemap_physics::TilemapPhysicsPlugin);
            try_restore_scene_snapshot(&mut app.world, scene).unwrap();
            me_physics::sync_bodies_and_colliders_2d(&mut app.world);
            let report = replay(&mut app, App::tick_fixed_once).unwrap();
            assert!(report.errors.is_empty(), "{:?}", report.errors);
            serde_json::to_value(report).unwrap()
        };
        let report = run(&source);
        assert_eq!(report, run(&binary));
        let samples = report["samples"].as_array().unwrap();
        let expected_counts = [1, 3, 1, 1, 6, 5, 3, 3, 1, 4, 18, 1];
        for (index, expected) in expected_counts.into_iter().enumerate() {
            let id = format!("CD2-{:02}", index + 1);
            assert_eq!(samples.iter().filter(|sample| sample["case"].as_str() == Some(id.as_str())).count(), expected, "{id}");
        }
        for sample in samples { println!("{sample}"); }
        let args = [VERIFY, "out", PROJECT, "fixture"].map(OsString::from);
        assert!(parse(&args).is_err());
    }
}
