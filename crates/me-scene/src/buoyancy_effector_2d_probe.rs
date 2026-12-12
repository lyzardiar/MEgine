//! Shared first-step evidence for the authored Editor scene and cooked Player startup scene.

use me_app::{App, Time};
use me_ecs::{Entity, SceneRecordId, World};
use me_physics::{BuoyancyEffector2D, BuoyancyStatus2D, PhysicsWorld2D, buoyancy_surface_2d, sample_physics_2d};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{ffi::OsString, fs, path::{Path, PathBuf}};

const VERIFY: &str = "--verify-buoyancy-effector-2d";
const PROJECT: &str = "--buoyancy-effector-project";
pub const LIQUID_ID: u64 = 41;
pub const TARGET_ID: u64 = 42;
const DT: f32 = 0.1;
const FIXED_STEPS: u64 = 8;
const EXPECTED_AUTHOR: BuoyancyEffector2D = BuoyancyEffector2D { enabled: true, surface_offset: -0.25, density: 2.0, linear_drag: 4.0, angular_drag: 8.0, affected_layers: 4 };

pub fn arguments(args: &[OsString]) -> Option<Result<(PathBuf, PathBuf), String>> {
    args.iter().any(|arg| arg == VERIFY || arg == PROJECT).then(|| {
        let (mut output, mut project, mut headless) = (None, None, false);
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            let target = match arg.to_str() {
                Some("--nographics") if !headless => { headless = true; continue; }
                Some(VERIFY) if output.is_none() => &mut output,
                Some(PROJECT) if project.is_none() => &mut project,
                _ => return Err(format!("unexpected buoyancy option {arg:?}")),
            };
            let value = args.next().filter(|value| !value.is_empty() && !value.to_string_lossy().starts_with("--"))
                .ok_or_else(|| format!("missing path for {arg:?}"))?;
            *target = Some(PathBuf::from(value));
        }
        if !headless { return Err(format!("{VERIFY} requires --nographics")); }
        Ok((output.ok_or("missing buoyancy report path")?, project.ok_or("missing buoyancy project path")?))
    })
}

pub fn find_entity(world: &mut World, stable_id: u64) -> Result<Entity, String> {
    let mut query = world.query::<(Entity, &SceneRecordId)>();
    let mut matches = query.iter(world).filter_map(|(entity, id)| (id.0 == stable_id).then_some(entity));
    let entity = matches.next().ok_or_else(|| format!("missing stable ID {stable_id}"))?;
    if matches.next().is_some() { return Err(format!("duplicate stable ID {stable_id}")); }
    Ok(entity)
}

pub fn replay(app: &mut App, scene: &Path) -> Result<Value, String> {
    let liquid = find_entity(&mut app.world, LIQUID_ID)?;
    let target = find_entity(&mut app.world, TARGET_ID)?;
    let value = app.world.get::<BuoyancyEffector2D>(liquid).copied();
    let surface = value.map(|value| buoyancy_surface_2d(&app.world, liquid, value));
    let before = sample_physics_2d(&app.world, &[], &[], &[target]);
    let before_body = before.bodies[0].ok_or("target has no body before the first step")?;
    if before.fixed_step != 0 { return Err(format!("startup was already at physics step {}", before.fixed_step)); }
    app.world.resource_mut::<Time>().fixed_dt = DT;
    app.world.resource_mut::<PhysicsWorld2D>().set_buoyancy_step_capture(true);
    app.tick_fixed_once();
    let after = sample_physics_2d(&app.world, &[], &[], &[target]);
    let mut physics = app.world.resource_mut::<PhysicsWorld2D>();
    let capture = physics.buoyancy_step_report().map(|report| {
        let immersions = report.immersions.iter().map(|sample| json!({
            "liquid_id": sample.liquid_id, "body_id": sample.body_id, "shape_count": sample.shape_count,
            "total_area": sample.total_area, "submerged_area": sample.submerged_area,
            "centroid": sample.centroid, "fraction": sample.fraction, "force": [0.0, sample.force_y], "torque": sample.torque,
        })).collect::<Vec<_>>();
        let impulses = report.bodies.iter().map(|sample| json!({
            "body_id": sample.body_id, "mass": sample.mass, "inertia": sample.inertia, "center": sample.center,
            "linear_impulse": sample.linear_impulse, "angular_impulse": sample.angular_impulse,
            "linear_before": sample.linear_before, "angular_before": sample.angular_before,
            "linear_after_step": sample.linear_after, "angular_after_step": sample.angular_after,
        })).collect::<Vec<_>>();
        json!({ "fixed_step": report.step, "immersions": immersions, "bodies": impulses })
    });
    physics.set_buoyancy_step_capture(false);
    let capture = capture.ok_or("missing buoyancy step capture")?;
    let after_body = after.bodies[0].ok_or("target has no body after the first step")?;
    let mut evidence = json!({
        "scene_loaded": scene, "fixed_dt": DT, "liquid_id": LIQUID_ID, "body_id": TARGET_ID,
        "author": value, "surface_y": surface.as_ref().and_then(|surface| surface.height),
        "before": { "linear": before_body.linear_velocity.to_array(), "angular": before_body.angular_velocity },
        "after": { "fixed_step": after.fixed_step, "linear": after_body.linear_velocity.to_array(), "angular": after_body.angular_velocity },
        "contacts": after.events.collisions.len(), "triggers": after.events.triggers.len(), "buoyancy": capture,
    });
    let active_height = surface.filter(|surface| surface.status == BuoyancyStatus2D::Configured).and_then(|surface| surface.height);
    let error = validate_first_step(value, active_height, &evidence).err();
    let mut steps = vec![evidence["after"].clone()];
    for expected in 2..=FIXED_STEPS {
        app.tick_fixed_once();
        let sample = sample_physics_2d(&app.world, &[], &[], &[target]);
        if sample.fixed_step != expected { return Err(format!("expected physics step {expected}, received {}", sample.fixed_step)); }
        let body = sample.bodies[0].ok_or_else(|| format!("target has no body after physics step {expected}"))?;
        if !body.linear_velocity.is_finite() || !body.angular_velocity.is_finite() {
            return Err(format!("target velocity is not finite after physics step {expected}"));
        }
        steps.push(json!({ "fixed_step": sample.fixed_step, "linear": body.linear_velocity.to_array(), "angular": body.angular_velocity }));
    }
    evidence["steps"] = json!(steps);
    Ok(json!({ "case": "BE2-07", "passed": error.is_none(), "error": error, "evidence": evidence }))
}

fn validate_first_step(value: Option<BuoyancyEffector2D>, height: Option<f32>, step: &Value) -> Result<(), String> {
    if value != Some(EXPECTED_AUTHOR) || height != Some(0.0) { return Err(format!("wrong fixture author values or active surface: {value:?}, {height:?}")); }
    let pi = std::f64::consts::PI;
    let close = |label: &str, actual: &Value, expected: f64, tolerance| {
        if actual.as_f64().is_some_and(|actual| (actual - expected).abs() <= tolerance) { Ok(()) }
        else { Err(format!("{label}: expected {expected}, received {actual}")) }
    };
    close("step", &step["after"]["fixed_step"], 1.0, 0.0)?;
    close("capture step", &step["buoyancy"]["fixed_step"], 1.0, 0.0)?;
    close("initial vx", &step["before"]["linear"][0], 3.0, 1e-5)?;
    close("initial vy", &step["before"]["linear"][1], -2.0, 1e-5)?;
    close("initial angular velocity", &step["before"]["angular"], 2.0, 1e-5)?;
    close("vx", &step["after"]["linear"][0], 2.5, 1e-4)?;
    close("vy", &step["after"]["linear"][1], -5.0 / 3.0, 1e-4)?;
    close("angular velocity", &step["after"]["angular"], 10.0 / 7.0, 1e-4)?;
    close("contacts", &step["contacts"], 0.0, 0.0)?;
    close("triggers", &step["triggers"], 0.0, 0.0)?;
    let immersion = &step["buoyancy"]["immersions"][0];
    close("area", &immersion["submerged_area"], pi * 0.5, 1e-5)?;
    close("centroid y", &immersion["centroid"][1], -4.0 / (3.0 * pi), 1e-5)?;
    close("force", &immersion["force"][1], 10.0 * pi, 2e-4)?;
    Ok(())
}

pub fn write_report(output: &Path, host: &str, cases: Vec<Value>) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|error| error.to_string())?;
    let mut file = fs::File::open(&exe).map_err(|error| error.to_string())?;
    let mut sha = Sha256::new();
    std::io::copy(&mut file, &mut sha).map_err(|error| error.to_string())?;
    let failures = cases.iter().filter(|case| case["passed"] != true).count();
    let count = cases.len();
    let report = json!({ "schema": 1, "host": host, "executable": exe, "executable_sha256": format!("{:x}", sha.finalize()),
        "args": std::env::args_os().skip(1).map(|arg| arg.to_string_lossy().into_owned()).collect::<Vec<_>>(), "cases": cases });
    if let Some(parent) = output.parent().filter(|parent| !parent.as_os_str().is_empty()) {
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    let data = serde_json::to_vec_pretty(&report).map_err(|error| error.to_string())?;
    fs::write(output, data).map_err(|error| format!("write {}: {error}", output.display()))?;
    println!("Buoyancy Effector 2D {host}: {}/{count} passed, {}", count - failures, output.display());
    if failures != 0 { return Err(format!("{failures} cases failed. See {}", output.display())); }
    Ok(())
}
