//! Shared report collection for the Editor and cooked Player probes.
use crate::{SceneAsset, save_scene_ron};
use me_app::{App, Time};
use me_base::Vec2;
use me_ecs::{Entity, LocalTransform, SceneActive, SceneRecordId, World};
use me_physics::{PhysicsWorld2D, RelativeBodyBinding2D, RelativeJoint2D, RelativeJointStatus2D,
    RigidBody2D, sample_physics_2d};
use me_project::{Project, RuntimeSceneCatalog, contained_file};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{ffi::OsString, fs, path::{Path, PathBuf}};

pub const VERIFY: &str = "--verify-relative-joint-2d";
pub const VERIFY_UI: &str = "--verify-relative-joint-2d-ui";
pub const PROJECT_FLAG: &str = "--relative-joint-project";
pub const STARTUP: &str = "RJ-01";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Source { Author, Cooked }

pub trait Host {
    fn reset(&mut self, path: &Path, scene: &SceneAsset) -> Result<(), String>;
    fn app(&mut self) -> &mut App;
}

pub fn options(args: &[OsString], flag: &str) -> Option<Result<(PathBuf, PathBuf), String>> {
    probe_options(args, flag, PROJECT_FLAG)
}

pub(super) fn probe_options(args: &[OsString], flag: &str, project_flag: &str) -> Option<Result<(PathBuf, PathBuf), String>> {
    args.iter().any(|arg| arg == flag).then(|| {
        let mut args = args.iter();
        let (mut headless, mut report, mut project) = (false, None, None);
        while let Some(arg) = args.next() {
            let target = match arg.to_str() {
                Some("--nographics") if !headless => { headless = true; continue; }
                Some(name) if name == flag && report.is_none() => &mut report,
                Some(name) if name == project_flag && project.is_none() => &mut project,
                _ => return Err(format!("unexpected option {arg:?}")),
            };
            let path = args.next().filter(|value| !value.is_empty() && !value.to_string_lossy().starts_with("--"))
                .ok_or_else(|| format!("missing path for {arg:?}"))?;
            *target = Some(PathBuf::from(path));
        }
        if !headless { return Err(format!("{flag} requires --nographics")); }
        Ok((report.ok_or("missing report path")?, project.ok_or("missing project path")?))
    })
}

fn message(err: impl std::fmt::Display) -> String { err.to_string() }

pub fn write_report(path: &Path, report: &Value) -> Result<(), String> {
    if let Some(parent) = path.parent().filter(|parent| !parent.as_os_str().is_empty()) {
        fs::create_dir_all(parent).map_err(message)?;
    }
    fs::write(path, serde_json::to_vec_pretty(report).map_err(message)?).map_err(message)
}

pub fn executable_sha256() -> Result<String, String> {
    Ok(sha256(&fs::read(std::env::current_exe().map_err(message)?).map_err(message)?))
}

fn sha256(bytes: &[u8]) -> String { format!("{:x}", Sha256::digest(bytes)) }

pub(super) fn relative(case: &str, source: Source) -> String {
    let extension = if source == Source::Cooked { "bin" } else { "ron" };
    format!("assets/scenes/{case}.mscene.{extension}")
}

pub(super) fn read(project: &Project, relative: &str, binary: bool) -> Result<(PathBuf, SceneAsset, Value), String> {
    let path = contained_file(&project.root, Path::new(relative), "RelativeJointSceneMissing").map_err(message)?;
    let bytes = fs::read(&path).map_err(message)?;
    let (scene, version, format) = if binary {
        let magic = bytes.get(..8).and_then(|bytes| std::str::from_utf8(bytes).ok())
            .ok_or_else(|| format!("{relative}: missing MSCENE header"))?;
        let version = magic.strip_prefix("MSCENE").and_then(|version| version.parse::<u32>().ok())
            .ok_or_else(|| format!("{relative}: unexpected magic {magic:?}"))?;
        (crate::format::decode_scene_bin(&bytes).map_err(message)?, version, magic.to_owned())
    } else {
        #[derive(Deserialize)]
        struct Header { schema_version: u32 }
        let header: Header = ron::de::from_bytes(&bytes).map_err(message)?;
        let text = std::str::from_utf8(&bytes).map_err(message)?;
        (crate::format::decode_scene_ron(text).map_err(message)?, header.schema_version, "RON".into())
    };
    let scene = crate::render_texture_binding::backfill_for_load(&path, scene);
    Ok((path, scene, json!({"path": relative, "format": format, "schema_version": version, "sha256": sha256(&bytes)})))
}

const CASES: &[(&str, u64)] = &[
    (STARTUP, 4), ("RJ-02-translation", 4), ("RJ-02-rotation", 1),
    ("RJ-03-offset", 3), ("RJ-03-wrap", 2), ("RJ-03-prefab", 3),
    ("RJ-04-capped", 4), ("RJ-04-no-force", 4), ("RJ-04-no-torque", 4), ("RJ-04-half-step", 2),
    ("RJ-05-disable", 5), ("RJ-05-remove", 5), ("RJ-05-restart", 1),
    ("RJ-06-world", 2), ("RJ-06-missing", 4), ("RJ-06-self", 4), ("RJ-06-disabled", 4),
    ("RJ-06-no-body", 4), ("RJ-06-inactive", 4),
    ("RJ-07-dynamic", 2), ("RJ-07-match", 2), ("RJ-07-locked", 2), ("RJ-07-eccentric", 1),
    ("RJ-08-ron", 4), ("RJ-08-bin", 4),
];

pub fn run(host: &mut impl Host, project: &Project, source: Source, output: &Path) -> Result<(), String> {
    let binary = source == Source::Cooked;
    let catalog = if binary {
        RuntimeSceneCatalog::from_build(project).map_err(message)?.ok_or("Player requires a production build scene catalog")?
    } else {
        project.scene_list().map_err(message)?.catalog
    };
    let startup = catalog.startup().map_err(message)?.load_path();
    let expected = relative(STARTUP, source);
    if startup != expected || project.manifest.startup_scene != expected {
        return Err(format!("startup scene must be {expected}, got {startup}"));
    }
    let mut originals = Vec::new();
    let mut tracks = Vec::new();
    for &(case, steps) in CASES {
        let name = if case == "RJ-05-restart" { "RJ-05-disable" } else { case };
        let author_path = relative(name, Source::Author);
        let relative = relative(name, source);
        let entry = catalog.active_entry(&author_path).ok_or_else(|| format!("{author_path}: missing from scene catalog"))?;
        if entry.path != author_path || entry.load_path() != relative {
            return Err(format!("{author_path}: unexpected catalog source or bundle {}", entry.load_path()));
        }
        if !binary && case.starts_with("RJ-08") {
            let old_binary = case.ends_with("bin");
            let ext = if old_binary { "bin" } else { "ron" };
            let old = format!("assets/witness/relative-joint-rj08-v69.mscene.{ext}");
            let (_, scene, provenance) = read(project, &old, old_binary)?;
            if provenance["schema_version"] != 69 { return Err(format!("{old}: expected schema 69")); }
            if scene.entities.iter().any(|row| row.relative_joint_2d.is_some())
                || !scene.entities.iter().any(|row| row.stable_id == 81 && row.rigid_body_2d.is_some() && row.collider_2d.is_some())
            {
                return Err(format!("{old}: legacy witness component layout changed"));
            }
            save_scene_ron(&project.root.join(&relative), &scene).map_err(message)?;
            originals.push(provenance);
        }
        let (path, scene, provenance) = read(project, &relative, binary)?;
        if binary && provenance["schema_version"] != crate::format::SCENE_SCHEMA_VERSION {
            return Err(format!("{relative}: Cook must write the current scene version"));
        }
        host.reset(&path, &scene)?;
        let samples = record(host.app(), case, steps).map_err(|error| format!("{case}: {error}"))?;
        tracks.push(json!({"case": case, "scene": provenance, "steps": samples}));
    }
    write_report(output, &json!({
        "schema": 1, "role": if binary { "player" } else { "editor" }, "startup_scene": expected,
        "candidate_commit": std::env::var("ME_RELATIVE_JOINT_CANDIDATE").ok(),
        "executable_sha256": executable_sha256()?, "legacy_sources": originals, "tracks": tracks
    }))
}

pub(super) fn entity(world: &mut World, id: u64) -> Result<Entity, String> {
    let mut ids = world.query::<(Entity, &SceneRecordId)>();
    let mut found = ids.iter(world).filter_map(|(entity, stable)| (stable.0 == id).then_some(entity));
    let entity = found.next().ok_or_else(|| format!("missing stable ID {id}"))?;
    if found.next().is_some() { return Err(format!("duplicate stable ID {id}")); }
    Ok(entity)
}

fn record(app: &mut App, case: &str, steps: u64) -> Result<Vec<Value>, String> {
    let legacy = case.starts_with("RJ-08");
    let (a_id, b_id) = if legacy { (81, None) } else if case == "RJ-03-prefab" { (101, Some(102)) }
        else { (1, Some(2)) };
    let a = entity(&mut app.world, a_id)?;
    let b = b_id.map(|id| entity(&mut app.world, id)).transpose()?;
    let saved = app.world.get::<RelativeJoint2D>(a).copied();
    if case == "RJ-06-no-body" && b.is_some_and(|entity| app.world.get::<RigidBody2D>(entity).is_some()) {
        return Err("fixture B already has a Rigidbody 2D".into());
    }
    let h = if case == "RJ-04-half-step" { 1.0 / 128.0 } else { 1.0 / 64.0 };
    app.world.resource_mut::<Time>().fixed_dt = h;
    app.tick(0.0);
    let mut samples = Vec::new();
    for n in 0..=steps {
        if n > 0 {
            let world = &mut app.world;
            match (case, n) {
                ("RJ-03-offset" | "RJ-03-prefab", 2) => world.get_mut::<LocalTransform>(b.ok_or("missing B")?)
                    .ok_or("missing B transform")?.translation[0] = 6.0,
                ("RJ-05-disable", 3 | 5) => world.get_mut::<RelativeJoint2D>(a).ok_or("missing joint")?.enabled = n == 5,
                ("RJ-05-remove", 3) => { world.entity_mut(a).remove::<RelativeJoint2D>(); }
                ("RJ-05-remove", 5) => { world.entity_mut(a).insert(saved.ok_or("missing original joint")?); }
                ("RJ-06-missing" | "RJ-06-self", 3) => {
                    world.get_mut::<RelativeJoint2D>(a).ok_or("missing joint")?.connected_body = RelativeBodyBinding2D::World;
                }
                ("RJ-06-disabled", 3) => world.get_mut::<RigidBody2D>(b.ok_or("missing B")?).ok_or("missing B rigid body")?.enabled = true,
                ("RJ-06-no-body", 3) => { world.entity_mut(b.ok_or("missing B")?).insert(RigidBody2D { kind: me_physics::BodyKind::Fixed, ..Default::default() }); }
                ("RJ-06-inactive", 3) => { world.entity_mut(a).insert(SceneActive(true)); }
                _ => {}
            }
            app.tick_fixed_once();
        }
        samples.push(sample(&mut app.world, a, a_id, b, b_id, n, h, legacy)?);
    }
    Ok(samples)
}

fn sample(world: &mut World, a: Entity, id: u64, b: Option<Entity>, b_id: Option<u64>, n: u64, h: f32, legacy: bool) -> Result<Value, String> {
    let joint_count = world.query::<&RelativeJoint2D>().iter(world).count();
    let body_entities = b.map_or_else(|| vec![a], |b| vec![a, b]);
    let physics = world.resource::<PhysicsWorld2D>();
    let step = sample_physics_2d(world, &[], &[], &body_entities);
    if step.fixed_step != n || (step.fixed_dt - h).abs() > 1e-8 {
        return Err(format!("expected F{n} at {h}, got F{} at {}", step.fixed_step, step.fixed_dt));
    }
    let report = physics.relative_joint_report(a);
    let joint = world.get::<RelativeJoint2D>(a);
    if report.is_some() != joint.is_some() || joint_count != usize::from(joint.is_some()) {
        return Err(format!("F{n}: joint report and world disagree"));
    }
    let (status, impulse, angular, diagnostics, count, a_inertia, b_inertia) = if let Some(report) = report {
        if report.fixed_step != n || report.stable_id != Some(id) || report.owner != a
            || (report.fixed_dt - if n == 0 { 0.0 } else { h }).abs() > 1e-8
        {
            return Err(format!("F{n}: stale solver report"));
        }
        let status = match report.status {
            RelativeJointStatus2D::Disabled => "Disabled".into(),
            RelativeJointStatus2D::Invalid(reason) => format!("{reason:?}"),
            RelativeJointStatus2D::World => "World".into(),
            RelativeJointStatus2D::Entity { entity, stable_id } if Some(entity) == b && Some(stable_id) == b_id => "Entity".into(),
            RelativeJointStatus2D::Entity { .. } => return Err("solver bound to unexpected entity".into()),
        };
        (status, report.linear_impulse, report.angular_impulse, report.diagnostics.iter().map(|reason| format!("{reason:?}")).collect::<Vec<_>>(),
            report.diagnostic_count, report.owner_body.map(|body| body.inertia), report.connected_body.map(|body| body.inertia))
    } else { ("Absent".into(), Vec2::ZERO, 0.0, Vec::new(), 0, None, None) };
    let settings = joint.map(|joint| {
        let connection = match joint.connected_body {
            RelativeBodyBinding2D::World => json!("World"),
            RelativeBodyBinding2D::Missing(id) => json!({"missing": id}),
            RelativeBodyBinding2D::Entity { stable_id, .. } => json!({"entity": stable_id}),
        };
        json!({"enabled": joint.enabled, "connected_body": connection, "auto_configure_offset": joint.auto_configure_offset,
            "linear_offset": joint.linear_offset, "angular_offset_deg": joint.angular_offset_deg, "max_force": joint.max_force,
            "max_torque": joint.max_torque, "correction_factor": joint.correction_factor, "collide_connected": joint.collide_connected})
    });
    let body = |index: usize, id: u64, inertia: Option<f32>| {
        step.bodies[index].map(|body| json!({"stable_id": id, "position": body.position.to_array(), "angle": body.angle,
            "velocity": body.linear_velocity.to_array(), "omega": body.angular_velocity, "mass": body.mass, "inertia": inertia}))
    };
    if legacy && (joint_count != 0 || world.get::<RigidBody2D>(a).is_none() || world.get::<me_physics::Collider2D>(a).is_none()) {
        return Err(format!("F{n}: legacy components changed"));
    }
    Ok(json!({"step": n, "dt": step.fixed_dt, "a_id": id, "b_id": b_id, "a": body(0, id, a_inertia),
        "b": b_id.and_then(|id| body(1, id, b_inertia)), "settings": settings, "status": status,
        "linear_impulse": impulse.to_array(), "angular_impulse": angular, "diagnostics": diagnostics,
        "diagnostic_count": count, "joint_count": joint_count, "solid_contacts": step.contacts.len(),
        "physics_bodies": physics.rigid_body_count()}))
}
