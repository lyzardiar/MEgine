//! Shared Editor and production Cook Player fixed-step Wheel Joint 2D replay.
use crate::{SceneAsset, format::SCENE_SCHEMA_VERSION, relative_joint_2d_probe::{Host, Source, entity, executable_sha256, probe_options, read, relative, write_report}, scene_switch::SceneInstance};
use me_app::{App, Time};
use me_base::Vec2;
use me_ecs::{LocalTransform, SceneRecordId};
use me_physics::{Collider2D, PhysicsWorld2D, RelativeJointBodySample2D, RigidBody2D, RuntimeBodyBinding, WheelJoint2D, WheelJointStatus2D, sample_physics_2d};
use me_project::{Project, RuntimeSceneCatalog};
use serde_json::{Value, json};
use std::{ffi::OsString, path::{Path, PathBuf}};

const VERIFY: &str = "--verify-wheel-joint-2d";
const PROJECT: &str = "--wheel-joint-project";
const CASES: &[(&str, u64)] = &[
    ("WJ2-01", 16), ("WJ2-01-rotating", 1), ("WJ2-02", 320), ("WJ2-03-critical", 64), ("WJ2-03-zero", 64),
    ("WJ2-04-positive", 8), ("WJ2-04-negative", 8), ("WJ2-04-dynamic", 8), ("WJ2-04-brake", 8),
    ("WJ2-05-positive", 4), ("WJ2-05-negative", 4), ("WJ2-05-half-positive", 4), ("WJ2-05-half-negative", 4),
    ("WJ2-05-zero", 4), ("WJ2-05-disabled", 4), ("WJ2-06-destroy", 5), ("WJ2-06-remove-body", 5), ("WJ2-06-filter", 3),
    ("WJ2-07-mirror", 0), ("WJ2-07-missing", 0), ("WJ2-07-old-ron", 1),
];
const A_ID: u64 = 10;
const B_ID: u64 = 42;

pub fn options(args: &[OsString]) -> Option<Result<(PathBuf, PathBuf), String>> { probe_options(args, VERIFY, PROJECT) }

pub fn run(host: &mut impl Host, project: &Project, source: Source, output: &Path) -> Result<(), String> {
    let cooked = source == Source::Cooked;
    let catalog = if cooked { RuntimeSceneCatalog::from_build(project).map_err(|error| error.to_string())?.ok_or("Player requires a production build scene catalog")? }
        else { project.scene_list().map_err(|error| error.to_string())?.catalog };
    let startup = relative(CASES[0].0, source);
    if catalog.startup().map_err(|error| error.to_string())?.load_path() != startup || project.manifest.startup_scene != startup {
        return Err(format!("expected startup scene {startup}"));
    }
    let mut tracks = Vec::with_capacity(CASES.len());
    for &(case, steps) in CASES {
        let author_path = relative(case, Source::Author);
        let path = relative(case, source);
        let entry = catalog.active_entry(&author_path).ok_or_else(|| format!("{case}: missing author entry"))?;
        if entry.path != author_path || entry.load_path() != path { return Err(format!("{case}: unexpected catalog source")); }
        let (path, scene, provenance) = read(project, &path, cooked)?;
        let legacy = case == "WJ2-07-old-ron";
        let version = if !cooked && legacy { 72 } else { SCENE_SCHEMA_VERSION };
        if provenance["schema_version"] != version { return Err(format!("{case}: expected source schema {version}")); }
        validate_archive(case, &scene)?;
        host.reset(&path, &scene)?;
        let samples = record(host.app(), case, steps).map_err(|error| format!("{case}: {error}"))?;
        tracks.push(json!({"case": case, "scene": provenance, "steps": samples}));
    }
    write_report(output, &json!({"schema": 1, "role": if cooked { "player" } else { "editor" }, "startup_scene": startup,
        "candidate_commit": std::env::var("ME_WHEEL_JOINT_CANDIDATE").ok(), "executable_sha256": executable_sha256()?, "tracks": tracks}))
}

fn validate_archive(case: &str, scene: &SceneAsset) -> Result<(), String> {
    let row = scene.entities.iter().find(|row| row.stable_id == A_ID).ok_or_else(|| format!("{case}: missing archive owner"))?;
    if row.rigid_body_2d.is_none() || row.collider_2d.is_none() { return Err(format!("{case}: base archive fields missing")); }
    if row.wheel_joint_2d.is_none() != (case == "WJ2-07-old-ron") { return Err(format!("{case}: unexpected wheel joint archive presence")); }
    Ok(())
}

fn record(app: &mut App, case: &str, steps: u64) -> Result<Vec<Value>, String> {
    let dt = if case.starts_with("WJ2-05-half") { 1.0 / 128.0 } else { 1.0 / 64.0 };
    app.world.resource_mut::<Time>().fixed_dt = dt;
    app.tick(0.0);
    let a = entity(&mut app.world, A_ID)?;
    let mut b = if matches!(case, "WJ2-07-missing" | "WJ2-07-old-ron") { None } else { Some(entity(&mut app.world, B_ID)?) };
    let replacement = if matches!(case, "WJ2-06-destroy" | "WJ2-06-remove-body") {
        let b = b.ok_or("missing lifecycle target")?;
        Some((*app.world.get::<LocalTransform>(b).ok_or("missing target transform")?, *app.world.get::<RigidBody2D>(b).ok_or("missing target body")?,
            app.world.get::<Collider2D>(b).cloned().ok_or("missing target collider")?, app.world.get::<SceneInstance>(b).copied()))
    } else { None };
    let mut samples = Vec::with_capacity(steps as usize + 1);
    for step in 0..=steps {
        match (case, step) {
            ("WJ2-06-destroy", 3) => {
                let (transform, body, collider, instance) = replacement.as_ref().ok_or("missing destruction setup")?;
                if !app.world.despawn(b.take().ok_or("missing destruction target")?) { return Err("target despawn failed".into()); }
                let mut substitute = app.world.spawn((SceneRecordId(99), *transform, *body, collider.clone()));
                if let Some(instance) = instance { substitute.insert(*instance); }
            }
            ("WJ2-06-remove-body", 3) => { app.world.entity_mut(b.ok_or("missing rigid body removal target")?).remove::<RigidBody2D>(); }
            ("WJ2-06-filter", 3) => app.world.get_mut::<WheelJoint2D>(a).ok_or("missing filter joint")?.enabled = false,
            ("WJ2-06-destroy" | "WJ2-06-remove-body", 5) => {
                let (transform, body, collider, instance) = replacement.as_ref().ok_or("missing restoration setup")?;
                if let Some(b) = b { app.world.entity_mut(b).insert(*body); }
                else {
                    let mut restored = app.world.spawn((SceneRecordId(B_ID), *transform, *body, collider.clone()));
                    if let Some(instance) = instance { restored.insert(*instance); }
                    b = Some(restored.id());
                }
                app.world.get_mut::<LocalTransform>(a).ok_or("missing owner transform")?.translation = [0.0; 3];
                app.world.resource_mut::<PhysicsWorld2D>().set_body_velocity(a, Vec2::ZERO);
            }
            _ => {}
        }
        if step > 0 { app.tick_fixed_once(); }
        let world = &app.world;
        let physics = world.resource::<PhysicsWorld2D>();
        let fixed = sample_physics_2d(world, &[], &[], &[a]);
        if fixed.fixed_step != step || (fixed.fixed_dt - dt).abs() > 1e-8 { return Err(format!("F{step}: unexpected simulation step or time")); }
        let contact = b.is_some_and(|b| physics.has_active_collision_pair(a, b));
        let report = physics.wheel_joint_report(a);
        if case == "WJ2-07-old-ron" {
            if report.is_some() || world.get::<WheelJoint2D>(a).is_some() || physics.active_wheel_joint_count() != 0 {
                return Err("old scene acquired a wheel joint".into());
            }
            samples.push(json!({"step": step, "dt": fixed.fixed_dt, "a_id": A_ID, "status": "Absent", "active_count": 0}));
            continue;
        }
        let report = report.ok_or_else(|| format!("F{step}: missing wheel joint report"))?;
        if report.owner != a || report.stable_id != Some(A_ID) || report.fixed_step != step
            || (report.fixed_dt - if step == 0 { 0.0 } else { dt }).abs() > 1e-8 { return Err(format!("F{step}: stale wheel joint report")); }
        let status = match report.status {
            WheelJointStatus2D::Active { entity, stable_id } if Some(entity) == b && stable_id == B_ID => "Active".to_owned(),
            WheelJointStatus2D::Active { .. } => return Err(format!("F{step}: unexpected live target")),
            WheelJointStatus2D::Invalid(reason) => format!("{reason:?}"),
            other => format!("{other:?}"),
        };
        let joint = report.settings;
        let (b_id, binding) = match joint.connected_body {
            RuntimeBodyBinding::Unassigned => (None, "Unassigned"),
            RuntimeBodyBinding::Missing(id) => (Some(id), "Missing"),
            RuntimeBodyBinding::Entity { stable_id, .. } => (Some(stable_id), "Entity"),
        };
        let geometry = report.geometry.map(|g| json!({"q_a": g.anchor_a.to_array(), "q_b": g.anchor_b.to_array(), "u": g.axis.to_array()}));
        let settings = json!({"enabled": joint.enabled, "local_anchor_a": joint.local_anchor_a, "local_anchor_b": joint.local_anchor_b,
            "auto_configure_connected_anchor": joint.auto_configure_connected_anchor, "suspension_axis_deg": joint.suspension_axis_deg,
            "frequency_hz": joint.frequency_hz, "damping_ratio": joint.damping_ratio, "motor_enabled": joint.motor_enabled,
            "target_speed_deg_per_sec": joint.target_speed_deg_per_sec, "max_motor_torque": joint.max_motor_torque, "collide_connected": joint.collide_connected});
        samples.push(json!({"step": step, "dt": fixed.fixed_dt, "a_id": A_ID, "b_id": b_id, "binding": binding, "status": status,
            "active_count": physics.active_wheel_joint_count(), "diagnostic_count": report.diagnostic_count,
            "diagnostics": report.diagnostics.iter().map(|reason| format!("{reason:?}")).collect::<Vec<_>>(),
            "contact": contact, "impulses": report.impulses, "a": report.owner_body.map(body), "b": report.connected_body.map(body),
            "q_a": report.anchor_a.map(|value| value.to_array()), "geometry": geometry, "settings": settings}));
    }
    Ok(samples)
}

fn body(sample: RelativeJointBodySample2D) -> Value {
    json!({"position": sample.pose.position.to_array(), "angle": sample.pose.angle_rad, "velocity": sample.linear_velocity.to_array(),
        "omega": sample.angular_velocity, "mass": sample.mass, "inertia": sample.inertia})
}
